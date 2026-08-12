//! Transliterated from `java/src/main/java/defpackage/Application.java`
//! (original `Main.class` in `Stalker_ru_nokn70.jar`).
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.
//!
//! The MIDlet: bring-up, the lifecycle callbacks, and `showScreen` -- the one
//! router every menu transition goes through.
//!
//! `showScreen` is two things at once. It records the *pending* screen and
//! context unconditionally, so `refreshCurrentScreen` can replay them, and it
//! installs the screen on the canvas only if `activate` accepted. Four
//! `MainMenuScreen` contexts refuse, which is how "exit", "open the site" and
//! "resume gameplay" are expressed as routes that never arrive.

use stalker_jvm::math::isub;
use stalker_jvm::{java_array_get, JavaError, JavaResult};
use stalker_platform::ResourceSource;

use crate::audio_manager::{self, AudioManagerState};
use crate::bitmap_font::BitmapFontState;
use crate::game_canvas::{self, GameCanvasState};
use crate::loading_screen::LoadingScreen;
use crate::main_menu::MainMenuScreen;
use crate::resource_manager::{self, image_slot, ResourceManagerState};
use crate::screens::{
    FramedKind, FramedScreen, FramedScreenStatics, InformationScreen, ListMenuExtra,
    ListMenuScreenState, ListMenuStatics, ScreenRef,
};
use crate::ui_layout::{self, UiLayoutState};
use crate::Game;

/// `MIDlet.getAppProperty(String)`.
///
/// A MIDlet's properties are the JAR manifest's main attributes overlaid by the
/// application descriptor. The platform resource source owns that install-time
/// distinction: a bare JAR exposes its manifest, while the native archive
/// source also reads a same-stem sidecar JAD when one exists.
pub fn get_app_property(source: &dyn ResourceSource, key: &str) -> Option<String> {
    source.application_property(key)
}

/// `Application()`.
///
/// The constructor's observable effect on shared state is that
/// `ResourceManager` is initialised -- reading `images[ImageSlot.SPLASH]` is
/// what forces its class initialiser, which opens `/d` -- and that three of the
/// nine `UiLayout` screen slots are filled. The remaining six are filled by
/// [`initialize_screens`], which the constructor does **not** call.
///
/// `DebugScreen.getOrCreate`, `Display.getDisplay`, `new GameCanvas()`,
/// `new Placeholder()`, `new GameplayScreen()`, `display.setCurrent`,
/// `showScreen` and `requestRepaint` all need the device runtime; none of them
/// writes state this port models yet.
pub fn construct(game: &mut Game, source: &dyn ResourceSource) {
    // `new LoadingScreen(ResourceManager.images[ImageSlot.SPLASH])` is the
    // first touch of ResourceManager, so its class initialiser runs here.
    game.resource_manager = resource_manager::class_init(source);
    let _splash = game.resource_manager.images[image_slot::SPLASH].clone();

    // Assigning UiLayout.loadingScreen is the first touch of UiLayout.
    ui_layout::class_init(&mut game.ui_layout, source);
    game.ui_layout.loading_screen = Some(ScreenRef::Loading);
    game.ui_layout.save_slot_screen = Some(ScreenRef::SaveSlot);
    game.ui_layout.settings_screen = Some(ScreenRef::Settings);
}

/// The ordered production `Application()` prefix through construction of its
/// `GameplayScreen`.
///
/// `new GameCanvas()` is the one host-bearing step: it acquires Graphics3D and
/// constructs MMAPI players. The callback sits at the exact Java position,
/// after `DebugScreen.getOrCreate("players")` and before the first
/// `ResourceManager.images` access. Everything on either side remains a
/// transliterated game operation rather than a Session-side approximation.
pub fn construct_runtime(
    mut game: Game,
    source: &dyn ResourceSource,
    initialize_canvas: impl FnOnce(&mut AudioManagerState) -> JavaResult<()>,
) -> JavaResult<Runtime> {
    let mut app = ApplicationState::jvm_defaults();
    app.selected_player_profile_index = -1;
    let mut debug = crate::debug_screen::DebugRegistry::default();
    debug.get_or_create("players")?;
    // `Application.instance = this; Display.getDisplay(instance)`. Session is
    // the sole Application/Display owner, so neither Java reference needs a
    // second stored mirror before construction of the sole Canvas below.
    let mut audio = AudioManagerState::default();
    initialize_canvas(&mut audio)?;

    // `new LoadingScreen(ResourceManager.images[SPLASH])`: the getstatic is
    // the first ResourceManager touch, so its class initializer precedes the
    // LoadingScreen object but follows GameCanvas.
    game.resource_manager = resource_manager::class_init(source);
    let splash = game.resource_manager.images[image_slot::SPLASH]
        .clone()
        .unwrap_or_else(|| "null".to_string());
    let loading = LoadingScreen::new(splash);
    // The putstatic is the first UiLayout touch and therefore initializes that
    // class only after the LoadingScreen constructor has completed.
    ui_layout::class_init(&mut game.ui_layout, source);
    game.ui_layout.loading_screen = Some(ScreenRef::Loading);

    let mut framed = FramedScreenStatics::default();
    framed.initialize_content_bounds();
    let mut save_slot = ListMenuScreenState::new(
        FramedKind::SaveSlot,
        ListMenuExtra::SaveSlot([None, None, None]),
    );
    save_slot.finish_java_constructor(&framed)?;
    game.ui_layout.save_slot_screen = Some(ScreenRef::SaveSlot);
    let mut settings =
        ListMenuScreenState::new(FramedKind::Settings, ListMenuExtra::Settings(vec![1, 1]));
    settings.finish_java_constructor(&framed)?;
    game.ui_layout.settings_screen = Some(ScreenRef::Settings);
    crate::placeholder::construct_object();
    let gameplay = crate::gameplay_screen::GameplayScreen::new(&mut debug)?;
    // `display.setCurrent(canvas)`. The host installs this sole canvas before
    // it can pump any repaint, preserving the asynchronous LCDUI boundary.
    Ok(Runtime::new_with_constructor_state(
        game, app, debug, audio, framed, loading, save_slot, settings, gameplay,
    ))
}

/// The ordered tail of `Application()` after the host has made its unique
/// canvas current and materialized the splash image handle.
pub fn finish_construction(
    runtime: &mut Runtime,
    clock: &dyn stalker_platform::Clock,
) -> JavaResult<()> {
    show_screen(
        runtime,
        ScreenRef::Loading,
        crate::loading_screen::loading_context::STARTUP_SPLASH,
        clock,
    )?;
    request_repaint(runtime);
    Ok(())
}

/// `Application`'s instance and static fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplicationState {
    /// `selectedPlayerProfileIndex`, **-1 by field initialiser**: no profile is
    /// selected until the save-slot list picks one, and `removeProfileAt` puts
    /// it back to -1.
    pub selected_player_profile_index: i8,
    pub player_count: i8,
    /// `pendingScreen` / `pendingContext` -- statics, written by every
    /// `showScreen` **before** activation is attempted, so they name the last
    /// requested transition rather than the last successful one.
    pub pending_screen: Option<ScreenRef>,
    pub pending_context: i8,
    pub notify_destroyed_count: i32,
    pub save_settings_count: i32,
    pub save_player_profiles_count: i32,
    pub platform_request_count: i32,
    /// The record `saveSettings` last wrote to `qpset`: sound, vibration and
    /// the profile count, in that order.
    pub settings_record: Option<Vec<i8>>,
    /// The record `savePlayerProfiles` last wrote to `qppla`: profile count,
    /// then one byte length and that many encoded glyph bytes per live slot.
    /// This is an emitted RMS record, not a second owner of the profile names.
    pub player_profiles_record: Option<Vec<i8>>,
    /// `RecordStore.deleteRecordStore("qpmrsp")` call count.
    pub deleted_profile_store_count: i32,
}

impl Default for ApplicationState {
    fn default() -> Self {
        let mut state = Self::jvm_defaults();
        state.selected_player_profile_index = -1;
        state
    }
}

impl ApplicationState {
    /// JVM allocation defaults, before `Application`'s instance field
    /// initializers execute.
    pub fn jvm_defaults() -> Self {
        Self {
            selected_player_profile_index: 0,
            player_count: 0,
            pending_screen: None,
            pending_context: 0,
            notify_destroyed_count: 0,
            save_settings_count: 0,
            save_player_profiles_count: 0,
            platform_request_count: 0,
            settings_record: None,
            player_profiles_record: None,
            deleted_profile_store_count: 0,
        }
    }
}

/// `PlayerNameScreen` -- `ConfirmationDialog`'s tables plus the name editor.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerNameScreenState {
    pub framed: FramedScreen,
    pub editor: crate::screen_state::PlayerNameScreen,
}

/// Everything the router reaches: the MIDlet, the canvas, shared statics, and
/// the complete screen graph.
///
/// Java holds these as statics on eight classes. They are one struct here for
/// the reason `docs/TRANSLITERATION.md` gives: a method that needs two of them
/// at once cannot be a `self` method.
#[derive(Debug, Clone, PartialEq)]
pub struct Runtime {
    pub app: ApplicationState,
    pub canvas: GameCanvasState,
    pub audio: AudioManagerState,
    pub layout: UiLayoutState,
    pub font: BitmapFontState,
    pub resources: ResourceManagerState,
    pub framed: FramedScreenStatics,
    pub loading: LoadingScreen,
    pub main_menu: MainMenuScreen,
    pub gameplay: crate::gameplay_screen::GameplayScreen,
    pub confirmation_dialog: FramedScreen,
    pub information: InformationScreen,
    pub list_menu: ListMenuScreenState,
    /// The three `ListMenuScreen` screen-reference statics, owned once across
    /// the base screen and both subclasses.
    pub list_menu_statics: ListMenuStatics,
    pub settings: ListMenuScreenState,
    pub save_slot: ListMenuScreenState,
    pub player_name: PlayerNameScreenState,
    pub debug: crate::debug_screen::DebugRegistry,
    /// `Hud`'s statics: the 2D overlay `GameplayScreen` draws over the world.
    ///
    /// `GameplayScreen` records no draw calls of its own -- on the device its
    /// overlay is `Hud.render()`, which reaches these statics directly. They
    /// live here for the same reason every other class's statics do.
    pub hud: crate::hud::HudRuntime,
    /// `GameState`'s statics. This is the sole owner: screens read these fields
    /// directly instead of keeping local mirrors that need synchronising.
    pub game_state: crate::game_state::GameState,
    /// Requests the router decided that only the host can carry out, because
    /// each needs the archive or a record store.
    ///
    /// `DebugScreen`'s raw digit-zero branch requested
    /// `RecordStore.listRecordStores()` followed by deletion of every result.
    /// The store contents remain host-owned; this is the synchronous call edge.
    pub record_store_wipe_requested: bool,
    /// `World.setDialogueTriggerCode(GameState.interactionWorldEntityIndex,
    /// DialogueTriggerCode.NONE)`, which the transfer screen performs on its
    /// way out. It needs the level, so it is latched for the host.
    /// `UiLayout.inventoryController` and the widgets it owns.
    pub inventory: crate::inventory_screens::InventoryScreens,
}

impl Runtime {
    /// `new Application()` far enough to route: the constructor's screen
    /// construction and its three `UiLayout` publications, without the display
    /// and audio bring-up.
    ///
    /// The constructor's own `showScreen(loadingScreen, STARTUP_SPLASH)` and
    /// `requestRepaint()` are **not** performed here, so a caller can observe
    /// the router from a known-empty state; [`construct_and_show_splash`] does
    /// the full sequence.
    pub fn new(game: Game) -> Self {
        // `Application()` registers `"players"` first; construction of its
        // `GameplayScreen` later registers `"timers"`.
        let mut debug = crate::debug_screen::DebugRegistry::default();
        debug
            .get_or_create("players")
            .expect("the first debugger fits the ten-slot registry");
        let mut game = game;
        game.ui_layout.loading_screen = Some(ScreenRef::Loading);
        let loading = LoadingScreen::default();
        let mut framed = FramedScreenStatics::default();
        framed.initialize_content_bounds();
        let mut save_slot = ListMenuScreenState::new(
            FramedKind::SaveSlot,
            ListMenuExtra::SaveSlot([None, None, None]),
        );
        save_slot
            .finish_java_constructor(&framed)
            .expect("fixed N70 list metrics have a nonzero row height");
        game.ui_layout.save_slot_screen = Some(ScreenRef::SaveSlot);
        let mut settings =
            ListMenuScreenState::new(FramedKind::Settings, ListMenuExtra::Settings(vec![1, 1]));
        settings
            .finish_java_constructor(&framed)
            .expect("fixed N70 list metrics have a nonzero row height");
        game.ui_layout.settings_screen = Some(ScreenRef::Settings);
        let gameplay = crate::gameplay_screen::GameplayScreen::new(&mut debug)
            .expect("the second debugger fits the ten-slot registry");
        Self::new_with_constructor_state(
            game,
            ApplicationState::default(),
            debug,
            AudioManagerState::default(),
            framed,
            loading,
            save_slot,
            settings,
            gameplay,
        )
    }

    /// Finishes `Application()` after the host-backed `GameCanvas` constructor
    /// has already acquired Graphics3D and initialized MMAPI players.
    ///
    /// Keeping those inputs explicit lets the production session preserve
    /// Java's constructor order: debugger registration, canvas/World/audio,
    /// ResourceManager splash access, three early screens, then GameplayScreen.
    #[allow(clippy::too_many_arguments)]
    pub fn new_with_constructor_state(
        game: Game,
        app: ApplicationState,
        debug: crate::debug_screen::DebugRegistry,
        audio: AudioManagerState,
        framed: FramedScreenStatics,
        loading: LoadingScreen,
        save_slot: ListMenuScreenState,
        settings: ListMenuScreenState,
        gameplay: crate::gameplay_screen::GameplayScreen,
    ) -> Self {
        let layout = game.ui_layout;
        let game_state = crate::game_state::GameState::new();
        let mut canvas = GameCanvasState::default();
        // SaveSlotScreen and SettingsScreen each end their superclass
        // constructor with Application.requestRepaint(). They were built
        // before this aggregate could own the already-existing Java canvas.
        game_canvas::repaint(&mut canvas);
        game_canvas::repaint(&mut canvas);
        Self {
            app,
            canvas,
            audio,
            information: InformationScreen::new(&framed),
            player_name: PlayerNameScreenState {
                framed: FramedScreen {
                    kind: FramedKind::PlayerName,
                    ..crate::screens::confirmation_dialog()
                },
                editor: crate::screen_state::PlayerNameScreen::default(),
            },
            layout,
            font: game.bitmap_font,
            resources: game.resource_manager,
            framed,
            loading,
            // These five objects do not exist yet in Java. Concrete storage is
            // unavoidable in this aggregate; initializeScreens replaces every
            // placeholder before publishing or invoking it. Use an inert main
            // menu value so its real constructor does not run early.
            main_menu: MainMenuScreen::default(),
            gameplay,
            confirmation_dialog: crate::screens::confirmation_dialog(),
            list_menu: ListMenuScreenState::new(FramedKind::ListMenu, ListMenuExtra::None),
            list_menu_statics: ListMenuStatics::default(),
            settings,
            save_slot,
            debug,
            hud: crate::hud::HudRuntime::default(),
            game_state,
            record_store_wipe_requested: false,
            inventory: crate::inventory_screens::InventoryScreens::default(),
        }
    }
}

/// `Application.initializeScreens()`.
///
/// Publishes the six remaining screens and then runs the eight `initialize()`
/// calls. `playerNameScreen` is never published into `UiLayout` -- the
/// application instance is its only holder -- which is why nothing can route to
/// it by table.
pub fn initialize_screens_runtime(runtime: &mut Runtime) -> JavaResult<()> {
    // Each Java object is constructed, retained on Application, and only then
    // published through UiLayout. Preserve that interleaving: constructors can
    // fail, and later constructors can observe the earlier publications.
    runtime.confirmation_dialog = crate::screens::confirmation_dialog();
    runtime.layout.confirmation_dialog_screen = Some(ScreenRef::ConfirmationDialog);

    // `playerNameScreen` is held only by Application and is never published.
    runtime.player_name = PlayerNameScreenState {
        framed: FramedScreen {
            kind: FramedKind::PlayerName,
            ..crate::screens::confirmation_dialog()
        },
        editor: crate::screen_state::PlayerNameScreen::default(),
    };

    runtime.information = InformationScreen::new(&runtime.framed);
    runtime.layout.information_screen = Some(ScreenRef::Information);

    runtime.list_menu = ListMenuScreenState::new(FramedKind::ListMenu, ListMenuExtra::None);
    runtime.list_menu.finish_java_constructor(&runtime.framed)?;
    request_repaint(runtime);
    runtime.layout.list_menu_screen = Some(ScreenRef::ListMenu);

    // `new InventoryController()` runs `initializeSharedWidgets` immediately
    // and dereferences both tables. The `/d` parse is caught by LoadingScreen,
    // but this constructor is outside that catch: missing tables must therefore
    // abort the surrounding render rather than silently leave inert widgets.
    if runtime.resources.composite_part_starts.is_none() || runtime.font.text_offsets.is_none() {
        return Err(JavaError::NullPointer);
    }
    runtime.inventory =
        crate::inventory_screens::InventoryScreens::new(&runtime.font, &runtime.resources)?;
    runtime.layout.inventory_controller = Some(ScreenRef::InventoryController);

    runtime.main_menu = MainMenuScreen::new(&runtime.layout);
    runtime.layout.main_menu_screen = Some(ScreenRef::MainMenu);

    // The eight calls below are in bytecode order. SaveSlotScreen is notably
    // absent: it inherits ListMenuScreen.initialize, but retail never invokes
    // it, so its back-route table remains null.
    runtime.loading.initialize(&runtime.layout);
    runtime.confirmation_dialog.initialize_confirmation_routes();
    runtime.player_name.framed.initialize_confirmation_routes();
    runtime.information.initialize();
    runtime.list_menu.initialize(&mut runtime.list_menu_statics);
    runtime.settings.initialize(&mut runtime.list_menu_statics);
    runtime.inventory.initialize();
    runtime.main_menu.initialize();
    Ok(())
}

/// `LoadingScreen.bootstrapResourcesAndScreens()`.
///
/// This is deliberately separate from [`Runtime::new`]: Java constructs and
/// displays the splash first, then its second paint consumes the still-open
/// `/d` stream, publishes/initializes the remaining screens, loads the initial
/// image set and reads RMS settings. Running this during host construction made
/// the resulting menu look right while leaving the original boot call graph
/// unreachable.
pub fn bootstrap_resources_and_screens(
    runtime: &mut Runtime,
    source: &dyn ResourceSource,
    settings_record: Option<&[u8]>,
    clock: &dyn stalker_platform::Clock,
) -> JavaResult<()> {
    runtime.resources.resource_operation_code = 1;
    if runtime.resources.resource_operation_code == 1 {
        if let Some(mut bootstrap) = runtime.resources.bootstrap_input.take() {
            let parsed = bootstrap.read_with(|input| {
                crate::bitmap_font::load_font(&mut runtime.font, input, 0)?;
                crate::bitmap_font::load_font(&mut runtime.font, input, 1)?;
                crate::bitmap_font::load_text_table(&mut runtime.font, input)?;
                resource_manager::read_sprite_tables(
                    &mut runtime.resources,
                    &mut runtime.layout,
                    input,
                );
                runtime.layout.font1_height = crate::bitmap_font::font_height(&runtime.font, 1)?;
                runtime.layout.font1_glyph10_width =
                    crate::bitmap_font::glyph_advance(&runtime.font, 1, 10)?;
                Ok::<(), JavaError>(())
            });
            runtime.resources.bootstrap_input = Some(bootstrap);
            if let Err(error) = parsed {
                // The original catches the whole `/d` parse and continues with
                // number tables, screen construction and image/settings load.
                eprintln!("LoadingScreen.bootstrapResourcesAndScreens: {error}");
            }
        } else {
            eprintln!("LoadingScreen.bootstrapResourcesAndScreens: java.lang.NullPointerException");
        }

        crate::bitmap_font::initialize_number_sprite_ids(&mut runtime.font);
        initialize_screens_runtime(runtime)?;
        resource_manager::load_initial_ui_images(&mut runtime.resources, source);

        load_settings_record(runtime, settings_record)?;
    }
    request_repaint(runtime);
    // Java's first timer poll is here, after all synchronous resource work.
    // Its thread then yields until expiration. The native host arms the same
    // timer here and resumes its poll from later paints, keeping the desktop
    // window responsive while preserving the 3000 ms deadline.
    runtime.loading.arm_minimum_splash_deadline(clock);
    Ok(())
}

/// The game-state half of `ResourceManager.loadSettings()` after RMS returns
/// record 1. A missing store is represented by `None` and swallowed; a short
/// record still throws at the first missing Java array access.
pub fn load_settings_record(runtime: &mut Runtime, record: Option<&[u8]>) -> JavaResult<()> {
    let Some(record) = record else {
        return Ok(());
    };
    // These are three distinct Java array reads and assignments.  Do not
    // preflight the length: a truncated record keeps every assignment that
    // completed before the first ArrayIndexOutOfBoundsException.
    runtime.audio.sound_setting = java_array_get(record, 0)? as i8;
    runtime.audio.vibration_setting = java_array_get(record, 1)? as i8;
    runtime.app.player_count = java_array_get(record, 2)? as i8;
    sync_from_audio_settings(runtime);
    Ok(())
}

/// `showScreen(Screen, byte)`.
///
/// The pending pair is written first and unconditionally; only an accepted
/// activation installs the screen. A refusing `activate` has usually already
/// changed the canvas itself -- `resumeGameplay` does -- so "returns false"
/// means "I have handled the transition", not "nothing happened".
pub fn show_screen(
    runtime: &mut Runtime,
    screen: ScreenRef,
    context: i8,
    clock: &dyn stalker_platform::Clock,
) -> JavaResult<()> {
    show_screen_nullable(runtime, Some(screen), context, clock)
}

/// The literal nullable Java signature of `showScreen(Screen, byte)`.
///
/// Most Rust callers have a concrete `ScreenRef`; LoadingScreen retains a
/// nullable `Screen` field, and Java publishes that null pending reference
/// before its virtual call throws. Keep that evaluation order at the one seam.
fn show_screen_nullable(
    runtime: &mut Runtime,
    screen: Option<ScreenRef>,
    context: i8,
    clock: &dyn stalker_platform::Clock,
) -> JavaResult<()> {
    runtime.app.pending_screen = screen;
    runtime.app.pending_context = context;
    let screen = screen.ok_or(JavaError::NullPointer)?;
    if activate(runtime, screen, context, clock)? {
        runtime.canvas.active_screen = Some(screen);
        game_canvas::repaint(&mut runtime.canvas);
        // System.gc()
    }
    Ok(())
}

/// `forceShowScreen(Screen, byte)`.
///
/// The same body with the result of `activate` **discarded**, so a screen that
/// refused is installed anyway.
pub fn force_show_screen(
    runtime: &mut Runtime,
    screen: ScreenRef,
    context: i8,
    clock: &dyn stalker_platform::Clock,
) -> JavaResult<()> {
    activate(runtime, screen, context, clock)?;
    runtime.canvas.active_screen = Some(screen);
    game_canvas::repaint(&mut runtime.canvas);
    // System.gc() -- a collection request has no Rust-observable game state.
    Ok(())
}

/// `refreshCurrentScreen()` -- replays the pending pair.
pub fn refresh_current_screen(
    runtime: &mut Runtime,
    clock: &dyn stalker_platform::Clock,
) -> JavaResult<()> {
    let screen = runtime.app.pending_screen;
    let context = runtime.app.pending_context;
    show_screen_nullable(runtime, screen, context, clock)
}

/// `resumeGameplay()` -- a bare assignment, with no activation and no repaint.
pub fn resume_gameplay(runtime: &mut Runtime) {
    runtime.canvas.active_screen = Some(ScreenRef::Gameplay);
}

/// `requestRepaint()`.
pub fn request_repaint(runtime: &mut Runtime) {
    game_canvas::repaint(&mut runtime.canvas);
}

/// `startApp()`.
///
/// Guarded entirely by `resumeRepaintPending`, so a start that was never
/// preceded by a hide does nothing at all -- including the very first one, which
/// is why the constructor has to paint by itself.
pub fn start_app(runtime: &mut Runtime, simulation_paused: &mut bool) {
    if runtime.canvas.resume_repaint_pending {
        runtime.canvas.hidden = false;
        runtime.canvas.resume_repaint_pending = false;
        *simulation_paused = false;
        // System.gc()
        request_repaint(runtime);
    }
}

/// `pauseApp()`.
///
/// Unlike `GameCanvas.hideNotify` this stops audio **unconditionally**, without
/// testing `soundEnabled` first.
pub fn pause_app(
    runtime: &mut Runtime,
    input: &mut crate::input_state::InputState,
    simulation_paused: &mut bool,
) {
    if runtime.canvas.hidden {
        return;
    }
    runtime.canvas.resume_repaint_pending = true;
    *simulation_paused = true;
    audio_manager::stop(&mut runtime.audio);
    runtime.canvas.hidden = true;
    // System.gc()
    input.clear_mapped_key_flags();
}

/// `destroyApp(boolean)` -- persists the settings, then notifies.
pub fn destroy_app(runtime: &mut Runtime) {
    save_settings(runtime);
    notify_destroyed(runtime);
}

/// `MIDlet.notifyDestroyed()`.
pub fn notify_destroyed(runtime: &mut Runtime) {
    runtime.app.notify_destroyed_count = runtime.app.notify_destroyed_count.wrapping_add(1);
}

/// `ResourceManager.saveSettings()` -- a three-byte `qpset` record.
pub fn save_settings(runtime: &mut Runtime) {
    runtime.app.save_settings_count = runtime.app.save_settings_count.wrapping_add(1);
    runtime.app.settings_record = Some(crate::save::write_settings_record(
        runtime.audio.sound_setting,
        runtime.audio.vibration_setting,
        runtime.app.player_count,
    ));
}

/// `ResourceManager.savePlayerProfiles()`.
///
/// `qppla` is an unversioned `DataOutputStream`: one signed-byte profile count,
/// followed by a signed-byte name length and the raw BitmapFont glyph bytes for
/// each live slot. Java dereferences every live slot before entering
/// `replaceRecordStore`; a null name therefore throws rather than being encoded
/// as empty.
pub fn save_player_profiles(runtime: &mut Runtime) -> JavaResult<()> {
    let names = get_player_name_records(runtime)?;
    let count = runtime.app.player_count;
    // Java constructs DataOutputStream(ByteArrayOutputStream) here. The sole
    // native Vec is both wrappers: writes remain ordered and this record
    // contains only bytes, so no endian conversion is hidden.
    let mut record = Vec::new();
    record.push(count);
    let mut index = 0i32;
    while index < count as i32 {
        let name = names
            .get(index as usize)
            .ok_or(JavaError::ArrayIndexOutOfBounds {
                index,
                length: names.len() as i32,
            })?
            .as_ref()
            .ok_or(JavaError::NullPointer)?;
        record.push(name.len() as i8);
        record.extend_from_slice(name);
        index = index.wrapping_add(1);
    }
    // `toByteArray()` publishes this Vec; ByteArrayOutputStream.close() is a
    // state-free operation on the already-copied in-memory bytes.
    runtime.app.player_profiles_record = Some(record);
    runtime.app.save_player_profiles_count = runtime.app.save_player_profiles_count.wrapping_add(1);
    Ok(())
}

/// `SettingsScreen.syncFromAudioSettings()`.
///
/// Copies the two persisted settings into the list rows and re-derives both
/// enable flags, so the settings screen never disagrees with `AudioManager`.
pub fn sync_from_audio_settings(runtime: &mut Runtime) {
    if let ListMenuExtra::Settings(values) = &mut runtime.settings.extra {
        values[0] = runtime.audio.sound_setting;
        values[1] = runtime.audio.vibration_setting;
    }
    runtime.audio.sound_enabled = runtime.audio.sound_setting == 1;
    runtime.audio.vibration_enabled = runtime.audio.vibration_setting == 1;
}

/// `Screen.activate(byte)`, dispatched on the screen's identity.
///
/// Java resolves this by virtual call; the port switches on the same tag the
/// routing tables carry. Both Java main-menu fields resolve to this one tag.
pub fn activate(
    runtime: &mut Runtime,
    screen: ScreenRef,
    context: i8,
    clock: &dyn stalker_platform::Clock,
) -> JavaResult<bool> {
    match screen {
        ScreenRef::Loading => runtime.loading.activate(context),
        ScreenRef::MainMenu => activate_main_menu(runtime, context),
        ScreenRef::ConfirmationDialog => runtime
            .confirmation_dialog
            .activate_confirmation_dialog(context),
        ScreenRef::Information => {
            let statics = runtime.framed;
            runtime.information.activate(context, &statics)
        }
        ScreenRef::ListMenu => activate_list(runtime, ListTarget::ListMenu, context, clock),
        ScreenRef::Settings => activate_list(runtime, ListTarget::Settings, context, clock),
        ScreenRef::SaveSlot => activate_list(runtime, ListTarget::SaveSlot, context, clock),
        ScreenRef::PlayerName => activate_player_name(runtime, context),
        // `GameplayScreen.activate` returns true and does nothing else.
        ScreenRef::Gameplay => Ok(runtime.gameplay.activate(context)),
        ScreenRef::Debug => Ok(runtime.debug.activate(context)),
        // `InventoryController.activate` selects one of eight child screens and
        // activates it, discarding the child's answer and always reporting
        // success.
        ScreenRef::InventoryController => runtime.inventory.activate(
            context,
            &runtime.resources,
            &runtime.game_state,
            clock,
            &mut runtime.canvas,
        ),
    }
}

/// Which of the three `ListMenuScreen` instances a dispatch means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListTarget {
    ListMenu,
    Settings,
    SaveSlot,
}

fn activate_list(
    runtime: &mut Runtime,
    target: ListTarget,
    context: i8,
    clock: &dyn stalker_platform::Clock,
) -> JavaResult<bool> {
    let statics = runtime.framed;
    let journal_count = runtime.game_state.fields.available_map_location_count as i32;
    let journal_text_ids = runtime
        .game_state
        .fields
        .available_map_location_text_ids
        .clone();
    let font = runtime.font.clone();
    let resources = runtime.resources.clone();
    let list = match target {
        ListTarget::ListMenu => &mut runtime.list_menu,
        ListTarget::Settings => &mut runtime.settings,
        ListTarget::SaveSlot => &mut runtime.save_slot,
    };
    let activated = list.activate_base(
        context,
        &statics,
        &mut runtime.layout,
        &font,
        &resources,
        &runtime.list_menu_statics,
        journal_count,
        journal_text_ids.as_deref(),
        clock,
    )?;
    if target == ListTarget::SaveSlot {
        // SaveSlotScreen.activate overwrites the base count only after the
        // superclass calculated visibleRowSpan, preserving its stale span.
        list.list.item_count = runtime.app.player_count as i32;
    }
    Ok(activated)
}

/// `PlayerNameScreen.activate(byte)`.
///
/// **At three profiles it evicts one before the player has typed anything**:
/// the record store is deleted, profile 0 is dropped, and the remaining
/// profiles are written back. There is no confirmation step, and the eviction
/// happens even if the player then cancels out of the editor.
fn activate_player_name(runtime: &mut Runtime, context: i8) -> JavaResult<bool> {
    if runtime.app.player_count == crate::screen_state::MAX_PROFILES {
        runtime.app.deleted_profile_store_count =
            runtime.app.deleted_profile_store_count.wrapping_add(1);
        remove_profile_at(runtime, 0)?;
        save_player_profiles(runtime)?;
    }
    runtime
        .player_name
        .framed
        .activate_confirmation_dialog(context)?;
    runtime.player_name.editor.name_length = 0;
    Ok(true)
}

/// `Application.appendPlayerNameRecord(byte[], byte)`.
///
/// The name is copied to exactly `length` bytes first, so the editor's
/// fixed-size buffer never reaches the profile table. The separate
/// [`append_profile_name`] call retains the original Java method boundary.
pub fn append_player_name_record(
    runtime: &mut Runtime,
    name_bytes: Option<&[i8]>,
    length: i8,
) -> JavaResult<()> {
    if length < 0 {
        return Err(JavaError::NegativeArraySize(length as i32));
    }
    // `new byte[length]` runs before `System.arraycopy` dereferences its source,
    // so allocation/negative-length failure wins over a null source.
    let mut copied = vec![0; length as usize];
    let name_bytes = name_bytes.ok_or(JavaError::NullPointer)?;
    let source = name_bytes
        .get(..length as usize)
        .ok_or(JavaError::ArrayIndexOutOfBounds {
            index: length as i32,
            length: name_bytes.len() as i32,
        })?;
    copied.copy_from_slice(source);
    append_profile_name(runtime, copied)
}

/// `SaveSlotScreen.appendProfileName(byte[])`.
///
/// The clamp to three profiles happens **after** the increment and after the
/// slot has been written, so appending at capacity writes past the array before
/// it clamps -- the original carries a comment saying callers must not do
/// that.
pub fn append_profile_name(runtime: &mut Runtime, copied: Vec<i8>) -> JavaResult<()> {
    let slot = runtime.app.player_count as usize;
    let ListMenuExtra::SaveSlot(names) = &mut runtime.save_slot.extra else {
        return Err(JavaError::ClassCast);
    };
    if slot >= names.len() {
        return Err(JavaError::ArrayIndexOutOfBounds {
            index: runtime.app.player_count as i32,
            length: names.len() as i32,
        });
    }
    names[slot] = Some(copied);
    runtime.app.player_count = (runtime.app.player_count as i32 + 1) as i8;
    if runtime.app.player_count > crate::screen_state::MAX_PROFILES {
        runtime.app.player_count = crate::screen_state::MAX_PROFILES;
    }
    runtime.save_slot.list.item_count = runtime.app.player_count as i32;
    let rows = stalker_jvm::math::idiv(
        runtime.framed.content_height,
        crate::ui_layout::LIST_ROW_HEIGHT,
    )?;
    runtime.save_slot.list.visible_row_span = rows.min(runtime.save_slot.list.item_count) as i8;
    Ok(())
}

/// `getPlayerNameRecords()` -- returns the live SaveSlotScreen array itself.
///
/// Rust callers receive a shared borrow rather than a copied vector, retaining
/// Java reference identity without publishing a second owner.
pub fn get_player_name_records(
    runtime: &Runtime,
) -> JavaResult<&[Option<Vec<i8>>; crate::screen_state::MAX_PROFILES as usize]> {
    match &runtime.save_slot.extra {
        ListMenuExtra::SaveSlot(names) => Ok(names),
        _ => Err(JavaError::ClassCast),
    }
}

/// `SaveSlotScreen.removeProfileAt(byte)`.
pub fn remove_profile_at(runtime: &mut Runtime, index: i8) -> JavaResult<()> {
    let content_height = runtime.framed.content_height;
    let row_height = crate::ui_layout::LIST_ROW_HEIGHT;
    let ListMenuExtra::SaveSlot(names) = &mut runtime.save_slot.extra else {
        return Err(JavaError::ClassCast);
    };
    let index = index as i32;
    let player_count = runtime.app.player_count as i32;
    if index < player_count - 1 {
        let from = index + 1;
        let count = player_count - index - 1;
        if index < 0
            || from < 0
            || count < 0
            || index + count > names.len() as i32
            || from + count > names.len() as i32
        {
            return Err(JavaError::ArrayIndexOutOfBounds {
                index,
                length: names.len() as i32,
            });
        }
        for offset in 0..count as usize {
            names[index as usize + offset] = names[from as usize + offset].clone();
        }
    }
    runtime.app.player_count = (runtime.app.player_count as i32 - 1) as i8;
    runtime.save_slot.list.item_count = runtime.app.player_count as i32;
    let rows = stalker_jvm::math::idiv(content_height, row_height)?;
    runtime.save_slot.list.visible_row_span = rows.min(runtime.save_slot.list.item_count) as i8;
    runtime.app.selected_player_profile_index = -1;
    Ok(())
}

/// Complete `MainMenuScreen.activate(byte)` against the canonical Runtime
/// owners, in Java statement order.
pub(crate) fn activate_main_menu(runtime: &mut Runtime, context: i8) -> JavaResult<bool> {
    match context {
        crate::main_menu::main_menu_context::REJECT => return Ok(false),
        crate::main_menu::main_menu_context::SHOW_WITH_MUSIC => audio_manager::play(
            &mut runtime.audio,
            audio_manager::sound_id::MENU_MUSIC,
            false,
            false,
        ),
        crate::main_menu::main_menu_context::EXIT_APPLICATION => {
            destroy_app(runtime);
            // `destroyApp` already notifies once; this is the explicit second
            // call after the caught MIDletStateChangeException boundary.
            notify_destroyed(runtime);
            return Ok(false);
        }
        crate::main_menu::main_menu_context::OPEN_SITE_THEN_EXIT => {
            runtime.app.platform_request_count = runtime.app.platform_request_count.wrapping_add(1);
            // `platformRequest` belongs to the host and can throw. The host
            // resumes this exact try/catch arm through
            // `complete_platform_request`; neither later statement may run
            // before that outcome is known.
            return Ok(false);
        }
        crate::main_menu::main_menu_context::RESUME_GAMEPLAY => {
            resume_gameplay(runtime);
            return Ok(false);
        }
        _ => {}
    }
    let has_profiles = runtime.app.player_count > 0;
    runtime
        .main_menu
        .select_menu_variant(has_profiles, &mut runtime.layout)?;
    if context != crate::main_menu::main_menu_context::DISABLE_SOUND {
        return Ok(true);
    }
    runtime.audio.sound_setting = 0;
    save_settings(runtime);
    sync_from_audio_settings(runtime);
    Ok(true)
}

/// Continues `activate(OPEN_SITE_THEN_EXIT)` after the host has attempted
/// `MIDlet.platformRequest`.
///
/// Success reaches `destroyApp(true)` inside Java's `try`; an exception skips
/// it. Both paths then fall through to `RESUME_GAMEPLAY` in the N70 bytecode.
pub fn complete_platform_request(runtime: &mut Runtime, succeeded: bool) {
    if succeeded {
        destroy_app(runtime);
    }
    resume_gameplay(runtime);
}

/// `MainMenuScreen.keyPressed(int)`'s activation arm.
///
/// Routes through the *active* destination tables, so which screen a row leads
/// to depends on whether a profile exists -- the same row index means different
/// things in the two variants.
pub fn main_menu_activate_selected(
    runtime: &mut Runtime,
    clock: &dyn stalker_platform::Clock,
) -> JavaResult<()> {
    let index = runtime.main_menu.selected_index;
    let slot = index as usize;
    let (screen, context) = {
        let screens = runtime
            .main_menu
            .active_destination_screens()
            .ok_or(JavaError::NullPointer)?;
        let contexts = runtime.main_menu.active_destination_contexts();
        let screen = *screens.get(slot).ok_or(JavaError::ArrayIndexOutOfBounds {
            index,
            length: screens.len() as i32,
        })?;
        let context = *contexts.get(slot).ok_or(JavaError::ArrayIndexOutOfBounds {
            index,
            length: contexts.len() as i32,
        })?;
        (screen, context)
    };
    show_screen(runtime, screen, context, clock)
}

/// Complete `MainMenuScreen.keyPressed(int)` at its Runtime ownership seam.
pub fn main_menu_key_pressed(
    runtime: &mut Runtime,
    raw_key_code: i32,
    device_game_action: game_canvas::DeviceGameAction<'_>,
    clock: &dyn stalker_platform::Clock,
) -> JavaResult<()> {
    // The returned action is deliberately discarded; the switch below still
    // receives the unchanged raw key.
    let _ = game_canvas::normalize_key_code(raw_key_code, device_game_action);
    if runtime.main_menu.key_pressed(raw_key_code) {
        main_menu_activate_selected(runtime, clock)?;
    }
    request_repaint(runtime);
    Ok(())
}

/// `GameCanvas.keyPressed(int)`, performing the delivery.
///
/// Only the three raw-code screens and the normalised menu screens are driven
/// here; gameplay's `InputState` path is `InputState.setRawKeyPressed` and is
/// left to its own transliteration.
pub fn canvas_key_pressed(
    runtime: &mut Runtime,
    raw_key_code: i32,
    device_game_action: game_canvas::DeviceGameAction<'_>,
    source: &dyn ResourceSource,
    world: &mut crate::world_state::World,
    effects: &mut Vec<crate::gameplay_input::GameplayInputEffect>,
    clock: &dyn stalker_platform::Clock,
) -> JavaResult<()> {
    let delivery = game_canvas::classify_key_pressed(
        runtime.canvas.active_screen,
        raw_key_code,
        device_game_action,
    );
    let code = match delivery {
        game_canvas::KeyDelivery::NoScreen => return Err(JavaError::NullPointer),
        game_canvas::KeyDelivery::RawInputState(_) => return Ok(()),
        game_canvas::KeyDelivery::ScreenRaw(code)
        | game_canvas::KeyDelivery::ScreenNormalized(code) => code,
    };
    match runtime.canvas.active_screen {
        Some(ScreenRef::MainMenu) => {
            main_menu_key_pressed(runtime, code, device_game_action, clock)
        }
        Some(ScreenRef::ConfirmationDialog) => {
            let context = runtime.confirmation_dialog.selected_context;
            // `keyPressed` reads both destination tables at the *selected*
            // context, so a context the tables are shorter than throws here
            // rather than at activation.
            let route = if code == crate::game_canvas::screen_action::SOFT_LEFT {
                Some(runtime.confirmation_dialog.secondary_route(context)?)
            } else if code == crate::game_canvas::screen_action::SOFT_RIGHT {
                Some(runtime.confirmation_dialog.primary_route(context)?)
            } else {
                None
            };
            match route {
                None => Ok(()),
                Some((screen, next)) => show_screen(runtime, screen, next, clock),
            }
        }
        Some(ScreenRef::Information) => {
            let statics = runtime.framed;
            let font = runtime.font.clone();
            let route = runtime.information.key_pressed(code, &font, &statics)?;
            if let Some((screen, next)) = route {
                show_screen(runtime, screen, next, clock)
            } else if matches!(
                code,
                crate::game_canvas::screen_action::UP | crate::game_canvas::screen_action::DOWN
            ) {
                request_repaint(runtime);
                Ok(())
            } else {
                Ok(())
            }
        }
        Some(ScreenRef::Settings) => settings_key_pressed(runtime, code, source, world, clock),
        Some(ScreenRef::ListMenu) => {
            list_key_pressed(runtime, ListTarget::ListMenu, code, source, world, clock)
        }
        Some(ScreenRef::SaveSlot) => save_slot_key_pressed(runtime, code, source, world, clock),
        Some(ScreenRef::PlayerName) => player_name_key_pressed(runtime, code, clock),
        Some(ScreenRef::Debug) => debug_key_pressed(runtime, code, device_game_action, clock),
        Some(ScreenRef::InventoryController) => {
            inventory_key_pressed(runtime, world, effects, code, clock)
        }
        // Loading has an intentionally empty handler. Gameplay is delivered to
        // InputState before this dispatch.
        // `LoadingScreen.keyPressed` is genuinely empty.
        _ => Ok(()),
    }
}

/// `DebugScreen.keyPressed(int)` through `GameCanvas`'s raw-code arm.
///
/// The screen normalizes the raw key a second time inside its own body. Its
/// calls into `Application` and RMS cross owners, so [`debug_screen::KeyOutcome`]
/// records them and this adapter performs them in the original order.
pub fn debug_key_pressed(
    runtime: &mut Runtime,
    raw_code: i32,
    device_game_action: game_canvas::DeviceGameAction<'_>,
    clock: &dyn stalker_platform::Clock,
) -> JavaResult<()> {
    let outcome = runtime.debug.key_pressed(raw_code, device_game_action)?;

    if let Some(selected) = outcome.selected_debugger {
        runtime.debug.active_index = selected;
        // `forceShowScreen` calls `activate`, which raises the chooser flag;
        // the next statement in DebugScreen.keyPressed lowers it again.
        force_show_screen(runtime, ScreenRef::Debug, 0, clock)?;
        runtime.debug.choosing_debugger = false;
    } else if outcome.request_repaint {
        request_repaint(runtime);
    }

    // This branch is outside the chooser/detail if-chain in Java, so a device
    // mapping that also selected a debugger still wipes RMS afterwards.
    if outcome.wipe_record_stores {
        runtime.record_store_wipe_requested = true;
    }
    Ok(())
}

/// The two assignments after `DebugScreen`'s RMS deletion loop.
///
/// They must remain behind the host operation: `listRecordStores()` returns
/// null when no stores exist, and the resulting NullPointerException prevents
/// both Java assignments from executing.
pub fn complete_debug_record_store_wipe(runtime: &mut Runtime) {
    runtime.app.player_count = 0;
    runtime.app.selected_player_profile_index = -1;
}

/// `PlayerNameScreen.keyPressed(int)` through the raw-code GameCanvas arm.
///
/// N70 constructs this screen but its retail destination tables never install
/// it. The virtual method still exists and GameCanvas has a dedicated type arm,
/// so forced-screen/oracle paths must preserve it without inventing a new menu
/// route.
pub fn player_name_key_pressed(
    runtime: &mut Runtime,
    raw_code: i32,
    clock: &dyn stalker_platform::Clock,
) -> JavaResult<()> {
    use crate::screen_state::Route;

    let outcome = runtime
        .player_name
        .editor
        .key_pressed(raw_code, &runtime.font)?;
    if !outcome.request_repaint {
        return Ok(());
    }

    match outcome.route {
        Route::LoadingSaveProfilesToGameplay => {
            let length = runtime.player_name.editor.name_length as i8;
            let name = runtime.player_name.editor.name_buffer;
            append_player_name_record(runtime, Some(&name), length)?;
            runtime.app.selected_player_profile_index =
                isub(runtime.app.player_count as i32, 1) as i8;
            show_screen(
                runtime,
                ScreenRef::Loading,
                crate::loading_screen::loading_context::SAVE_PROFILES_TO_GAMEPLAY,
                clock,
            )?;
        }
        Route::MainMenuWithMusic => show_screen(
            runtime,
            ScreenRef::MainMenu,
            crate::main_menu::main_menu_context::SHOW_WITH_MUSIC,
            clock,
        )?,
        Route::None => {}
    }
    request_repaint(runtime);
    Ok(())
}

/// `SaveSlotScreen.keyPressed(int)` before its `ListMenuScreen` fallback.
///
/// Dispatching this object straight to [`list_key_pressed`] loses Java virtual
/// dispatch: its three zero-initialised `itemTextIds` make the base activation
/// arm inert, while the subclass is supposed to select a profile and resume.
pub fn save_slot_key_pressed(
    runtime: &mut Runtime,
    action: i32,
    source: &dyn ResourceSource,
    world: &mut crate::world_state::World,
    clock: &dyn stalker_platform::Clock,
) -> JavaResult<()> {
    use crate::screen_state::screen_action;
    match action {
        screen_action::SOFT_RIGHT | screen_action::FIRE => {
            runtime.app.selected_player_profile_index =
                runtime.save_slot.list.selected_item_index as i8;
            // synchronized (this) {}
            show_screen(
                runtime,
                ScreenRef::MainMenu,
                crate::main_menu::main_menu_context::RESUME_GAMEPLAY,
                clock,
            )
        }
        screen_action::SOFT_LEFT => {
            // synchronized (this) {}
            show_screen(
                runtime,
                ScreenRef::MainMenu,
                crate::main_menu::main_menu_context::SHOW_WITH_MUSIC,
                clock,
            )?;
            request_repaint(runtime);
            Ok(())
        }
        _ => list_key_pressed(runtime, ListTarget::SaveSlot, action, source, world, clock),
    }
}

/// `InventoryController.keyPressed(int)` -- `activeScreen.keyPressed(i)`.
///
/// The child decides; this carries out the two transitions the children reach
/// `Application.showScreen` for. The transfer and trade screens also release
/// the UI atlases on the way out, and the transfer screen clears the
/// interaction's dialogue trigger -- latched here for the host, which owns the
/// archive and the world.
pub fn inventory_key_pressed(
    runtime: &mut Runtime,
    world: &mut crate::world_state::World,
    effects: &mut Vec<crate::gameplay_input::GameplayInputEffect>,
    action: i32,
    clock: &dyn stalker_platform::Clock,
) -> JavaResult<()> {
    use crate::inventory_screens::InventoryRoute;
    let resources = runtime.resources.clone();
    // `World.simulationTimeMillis`, which `selectWeaponSlot` stamps onto the
    // weapon-switch animation when equipping a rifle from the strip. The
    // World-owned value is passed into this call instead of mirrored in Hud.
    let route = {
        let (inventory, state, hud, canvas) = (
            &mut runtime.inventory,
            &mut runtime.game_state,
            &mut runtime.hud.timing,
            &mut runtime.canvas,
        );
        inventory.key_pressed(
            action,
            state,
            world,
            hud,
            effects,
            crate::inventory_screens::InventoryKeyInput {
                resources: &resources,
                clock,
            },
            canvas,
        )?
    };
    match route {
        InventoryRoute::None => {}
        InventoryRoute::PauseMenu => show_screen(
            runtime,
            ScreenRef::ListMenu,
            crate::screen_state::list_menu_context::PAUSE_MENU,
            clock,
        )?,
        InventoryRoute::ResumeGameplay => {
            crate::resource_manager::release_ui_images(&mut runtime.resources);
            show_screen(
                runtime,
                ScreenRef::MainMenu,
                crate::main_menu::main_menu_context::RESUME_GAMEPLAY,
                clock,
            )?;
        }
        InventoryRoute::ResumeGameplayThenClearDialogue => {
            crate::resource_manager::release_ui_images(&mut runtime.resources);
            show_screen(
                runtime,
                ScreenRef::MainMenu,
                crate::main_menu::main_menu_context::RESUME_GAMEPLAY,
                clock,
            )?;
            clear_inventory_dialogue_trigger(runtime, world)?;
        }
        InventoryRoute::ClearDialogueThenResumeGameplay => {
            clear_inventory_dialogue_trigger(runtime, world)?;
            crate::resource_manager::release_ui_images(&mut runtime.resources);
            show_screen(
                runtime,
                ScreenRef::MainMenu,
                crate::main_menu::main_menu_context::RESUME_GAMEPLAY,
                clock,
            )?;
        }
    }
    request_repaint(runtime);
    Ok(())
}

fn clear_inventory_dialogue_trigger(
    runtime: &Runtime,
    world: &mut crate::world_state::World,
) -> JavaResult<()> {
    crate::world_updates::set_dialogue_trigger_code(
        world,
        runtime.game_state.fields.interaction_world_entity_index,
        crate::world_updates::DIALOGUE_TRIGGER_NONE,
    )
}

/// `SettingsScreen.keyPressed(int)`.
///
/// Two rows, each toggled by **SELECT or FIRE** rather than by left/right, and
/// the left soft key leaves through a `LoadingScreen` interstitial that
/// persists the settings record on the way out.
///
/// The `-1` arm is a **dormant branch**: no audited N70 call site ever writes
/// that sentinel into `settingValues`, so the profile-deleting path it guards
/// is unreachable. It is transliterated anyway because the bytecode is there.
///
/// Turning sound off stops the player, which is why the settings screen is the
/// one place a running menu track can be silenced.
pub fn settings_key_pressed(
    runtime: &mut Runtime,
    action: i32,
    source: &dyn ResourceSource,
    world: &mut crate::world_state::World,
    clock: &dyn stalker_platform::Clock,
) -> JavaResult<()> {
    use crate::screen_state::{list_redraw_mode, screen_action};
    let selected = runtime.settings.list.selected_item_index;
    let selecting = action == screen_action::SOFT_RIGHT || action == screen_action::FIRE;
    if selecting {
        let value =
            match &runtime.settings.extra {
                ListMenuExtra::Settings(values) => values.get(selected as usize).copied().ok_or(
                    JavaError::ArrayIndexOutOfBounds {
                        index: selected,
                        length: values.len() as i32,
                    },
                )?,
                _ => return Err(JavaError::ClassCast),
            };
        if value != -1 {
            if let ListMenuExtra::Settings(values) = &mut runtime.settings.extra {
                values[selected as usize] = if values[selected as usize] == 0 { 1 } else { 0 };
                runtime.audio.sound_setting = values[0];
                runtime.audio.vibration_setting = values[1];
            }
            runtime.audio.sound_enabled = runtime.audio.sound_setting == 1;
            runtime.audio.vibration_enabled = runtime.audio.vibration_setting == 1;
            if !runtime.audio.sound_enabled {
                audio_manager::stop(&mut runtime.audio);
            }
            runtime.settings.list.redraw_mode = list_redraw_mode::FULL;
            request_repaint(runtime);
            return Ok(());
        }
    }
    if selecting {
        // Java's `else if` evaluates the same array access a second time after
        // the first condition observed -1. Keep that evaluation boundary and
        // its possible array failure instead of caching across the branches.
        let value =
            match &runtime.settings.extra {
                ListMenuExtra::Settings(values) => values.get(selected as usize).copied().ok_or(
                    JavaError::ArrayIndexOutOfBounds {
                        index: selected,
                        length: values.len() as i32,
                    },
                )?,
                _ => return Err(JavaError::ClassCast),
            };
        if value == -1 {
            // The dormant sentinel branch: delete the profile store, drop the
            // selected profile, and save the rest through the loading screen.
            runtime.app.deleted_profile_store_count =
                runtime.app.deleted_profile_store_count.wrapping_add(1);
            let index = runtime.app.selected_player_profile_index;
            remove_profile_at(runtime, index)?;
            show_screen(
                runtime,
                ScreenRef::Loading,
                crate::loading_screen::loading_context::SAVE_PROFILES_TO_SETTINGS,
                clock,
            )?;
            request_repaint(runtime);
            return Ok(());
        }
    }
    if action == screen_action::SOFT_LEFT {
        show_screen(
            runtime,
            ScreenRef::Loading,
            crate::loading_screen::loading_context::SAVE_SETTINGS,
            clock,
        )?;
        request_repaint(runtime);
        return Ok(());
    }
    list_key_pressed(runtime, ListTarget::Settings, action, source, world, clock)?;
    request_repaint(runtime);
    Ok(())
}

/// `ListMenuScreen.keyPressed(int)`, performing the routes it decides.
///
/// The navigation body is [`crate::screen_state::ListMenuScreen::key_pressed`];
/// this applies the `Screen` transitions it records. Row 0 of the pause menu
/// **resumes the simulation before routing**, and row 1 tears the world down
/// first -- both are decided in the body and replayed here.
pub fn list_key_pressed(
    runtime: &mut Runtime,
    target: ListTarget,
    action: i32,
    source: &dyn ResourceSource,
    world_state: &mut crate::world_state::World,
    clock: &dyn stalker_platform::Clock,
) -> JavaResult<()> {
    use crate::screen_state::Route;
    let row_height = crate::ui_layout::LIST_ROW_HEIGHT;
    let font_height = crate::bitmap_font::font_height(&runtime.font, 0)?;
    let (context, route, activated, world_unloaded, simulation_resumed) = {
        let list = match target {
            ListTarget::ListMenu => &mut runtime.list_menu,
            ListTarget::Settings => &mut runtime.settings,
            ListTarget::SaveSlot => &mut runtime.save_slot,
        };
        let context = list.framed.selected_context;
        let (route, activated, world_unloaded, simulation_resumed) = list.list.key_pressed(
            action,
            context,
            &runtime.game_state,
            row_height,
            font_height,
        )?;
        (
            context,
            route,
            activated,
            world_unloaded,
            simulation_resumed,
        )
    };

    if world_unloaded {
        crate::world_mode::unload_world(world_state)?;
        crate::resource_manager::load_image(
            &mut runtime.resources,
            source,
            crate::resource_manager::image_slot::MENU_ONLY,
        );
    }
    if simulation_resumed {
        world_state.simulation_paused = false;
    }

    // Both navigation arms request a repaint at their common Java tail. Their
    // array reads happen inside `key_pressed`, so a failure above skips it.
    if matches!(
        action,
        crate::screen_state::screen_action::UP
            | crate::screen_state::key_code::DIGIT_2
            | crate::screen_state::screen_action::DOWN
            | crate::screen_state::key_code::DIGIT_8
    ) {
        request_repaint(runtime);
        return Ok(());
    }

    match route {
        Route::MainMenuWithMusic => {
            // Java evaluates the screen array access before the parallel
            // context array access. Preserve both null and signed-index
            // failures instead of clamping the context to slot zero.
            let (screen, next) = {
                let list = match target {
                    ListTarget::ListMenu => &runtime.list_menu,
                    ListTarget::Settings => &runtime.settings,
                    ListTarget::SaveSlot => &runtime.save_slot,
                };
                let screens = list
                    .framed
                    .secondary_destination_screens_by_context
                    .as_ref()
                    .ok_or(JavaError::NullPointer)?;
                let screen =
                    *screens
                        .get(context as usize)
                        .ok_or(JavaError::ArrayIndexOutOfBounds {
                            index: context as i32,
                            length: screens.len() as i32,
                        })?;
                let contexts = list
                    .framed
                    .secondary_destination_contexts_by_context
                    .as_ref()
                    .ok_or(JavaError::NullPointer)?;
                let next =
                    *contexts
                        .get(context as usize)
                        .ok_or(JavaError::ArrayIndexOutOfBounds {
                            index: context as i32,
                            length: contexts.len() as i32,
                        })?;
                (screen, next)
            };
            return show_screen(runtime, screen, next, clock);
        }
        Route::None => {}
        // Routes emitted only by subclass overrides are handled before this
        // base-class dispatcher.
        _ => return Ok(()),
    }

    let Some(item) = activated else {
        return Ok(());
    };

    // The world-map row enters the map before evaluating either destination
    // table. This call was previously absent from the live menu path.
    if item == crate::screen_state::screen_action::RIGHT {
        let mut label_lines = std::mem::take(&mut runtime.hud.map_location_label_lines);
        let result = crate::map_travel::enter_map_travel_screen(
            &runtime.font,
            &mut runtime.game_state,
            world_state,
            &mut label_lines,
        );
        runtime.hud.map_location_label_lines = label_lines;
        result?;
    }

    let (screen, next) = {
        let list = match target {
            ListTarget::ListMenu => &runtime.list_menu,
            ListTarget::Settings => &runtime.settings,
            ListTarget::SaveSlot => &runtime.save_slot,
        };
        let screens = list
            .item_destination_screens
            .as_ref()
            .ok_or(JavaError::NullPointer)?;
        let screen = *screens
            .get(item as usize)
            .ok_or(JavaError::ArrayIndexOutOfBounds {
                index: item,
                length: screens.len() as i32,
            })?;
        let contexts = list
            .item_destination_contexts
            .as_ref()
            .ok_or(JavaError::NullPointer)?;
        let next = *contexts
            .get(item as usize)
            .ok_or(JavaError::ArrayIndexOutOfBounds {
                index: item,
                length: contexts.len() as i32,
            })?;
        (screen, next)
    };

    show_screen(runtime, screen, next, clock)?;
    if item == crate::screen_state::screen_action::NONE {
        // Row zero releases the UI set after the destination activation.
        crate::resource_manager::release_ui_images(&mut runtime.resources);
        return Ok(());
    }
    if item != crate::screen_state::screen_action::RIGHT
        && item != crate::screen_state::screen_action::DOWN
    {
        // Only the switch default has the explicit repaint after showScreen.
        request_repaint(runtime);
    }
    Ok(())
}

/// The host-owned call, if any, reached in the middle of
/// `LoadingScreen.performSynchronousResourceAction`.
///
/// This value is a stack continuation returned to the native caller. It is not
/// stored on [`Runtime`], so the host must execute it before asking us to finish
/// the same Java transition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadingHostAction {
    PersistSettings,
    PersistPlayerProfiles,
    StartNewGame,
    LoadSavedGame,
}

/// Applies the immediate continuation returned by `LoadingScreen.render`.
///
/// The interstitial transitions on its **first** paint, so the frame that draws
/// "loading" is also the frame that installs the destination. If the resource
/// action crosses into RMS or the loaded world, this returns that one host call
/// before resetting `resourceOperationCode`, routing, or requesting the tail
/// repaint. The host then calls [`complete_loading_host_action`] synchronously.
pub fn apply_loading_action(
    runtime: &mut Runtime,
    action: crate::loading_screen::LoadingAction,
    source: &dyn ResourceSource,
    settings_record: Option<&[u8]>,
    clock: &dyn stalker_platform::Clock,
) -> JavaResult<Option<LoadingHostAction>> {
    use crate::loading_screen::LoadingAction;
    match action {
        LoadingAction::None => {}
        LoadingAction::RequestRepaint => request_repaint(runtime),
        LoadingAction::BootstrapResourcesAndScreens => {
            bootstrap_resources_and_screens(runtime, source, settings_record, clock)?;
        }
        LoadingAction::FinishStartupTransition => {
            // Tail of bootstrapResourcesAndScreens, after the strict timer.
            runtime.loading.startup_splash_label = None;
            runtime.resources.transient_image_index = 0;
            runtime.resources.resource_operation_code =
                resource_action::RELEASE_TRANSIENT_IMAGE as i32;

            // Back in completeCurrentTransition's SPLASH arm.
            runtime.resources.images[image_slot::SPLASH] = None;
            // System.gc()
            if runtime.audio.sound_setting != 1 {
                show_screen(
                    runtime,
                    ScreenRef::MainMenu,
                    crate::main_menu::main_menu_context::SHOW_WITH_MUSIC,
                    clock,
                )?;
            } else {
                show_screen(
                    runtime,
                    ScreenRef::ConfirmationDialog,
                    crate::screens::confirmation_context::ENABLE_SOUND,
                    clock,
                )?;
            }
        }
        LoadingAction::TextTransition => {
            if let Some(host_action) = perform_synchronous_resource_action(runtime)? {
                return Ok(Some(host_action));
            }
            finish_loading_text_transition(runtime, clock)?;
        }
    }
    Ok(None)
}

/// `LoadingScreen.performSynchronousResourceAction()`.
///
/// Five of the eleven action codes have an arm; the rest are no-ops in this
/// build. The method reads `this.resourceAction` itself. RMS and loaded-world
/// calls return one ephemeral host continuation at their exact Java position.
fn perform_synchronous_resource_action(
    runtime: &mut Runtime,
) -> JavaResult<Option<LoadingHostAction>> {
    let action = runtime.loading.resource_action;
    match action {
        resource_action::SAVE_SETTINGS => {
            save_settings(runtime);
            return Ok(Some(LoadingHostAction::PersistSettings));
        }
        resource_action::SAVE_PLAYER_PROFILES => {
            save_player_profiles(runtime)?;
            return Ok(Some(LoadingHostAction::PersistPlayerProfiles));
        }
        resource_action::RELEASE_TRANSIENT_IMAGE => {
            resource_manager::release_transient_image(&mut runtime.resources)
        }
        resource_action::START_NEW_GAME => {
            return Ok(Some(LoadingHostAction::StartNewGame));
        }
        resource_action::LOAD_SAVED_GAME => {
            return Ok(Some(LoadingHostAction::LoadSavedGame));
        }
        _ => {}
    }
    Ok(None)
}

/// Resumes the text-loading call after its synchronous host operation.
pub fn complete_loading_host_action(
    runtime: &mut Runtime,
    clock: &dyn stalker_platform::Clock,
) -> JavaResult<()> {
    finish_loading_text_transition(runtime, clock)
}

fn finish_loading_text_transition(
    runtime: &mut Runtime,
    clock: &dyn stalker_platform::Clock,
) -> JavaResult<()> {
    runtime.resources.resource_operation_code = 0;
    let screen = runtime.loading.return_screen;
    let context = runtime.loading.return_context;
    show_screen_nullable(runtime, screen, context, clock)?;
    request_repaint(runtime);
    Ok(())
}

/// `ResourceAction` -- the five codes `performSynchronousResourceAction`
/// switches on. The other six slots of `resourceActionByActivationContext` have
/// no arm and are no-ops in this build.
pub mod resource_action {
    pub const SAVE_SETTINGS: i8 = 4;
    pub const SAVE_PLAYER_PROFILES: i8 = 5;
    pub const RELEASE_TRANSIENT_IMAGE: i8 = 8;
    pub const START_NEW_GAME: i8 = 11;
    pub const LOAD_SAVED_GAME: i8 = 12;
}

#[cfg(test)]
mod tests {
    use super::*;
    use stalker_platform::MemoryResourceSource;

    fn routed_runtime() -> Runtime {
        let mut game = Game::new();
        game.resource_manager = ResourceManagerState::synthetic(49, 16);
        let source = MemoryResourceSource::new();
        ui_layout::class_init(&mut game.ui_layout, &source);
        // One glyph per text record is enough to exercise text 60's raw
        // alphabet byte without pulling the archive into a unit test.
        game.bitmap_font.text_offsets = Some((0..=400).map(|offset| offset as i16).collect());
        game.bitmap_font.text_glyphs = Some((0..400).map(|glyph| glyph as i8).collect());
        let mut runtime = Runtime::new(game);
        initialize_screens_runtime(&mut runtime).unwrap();
        runtime
    }

    #[test]
    fn a_manifest_attribute_reads_back() {
        let mut source = MemoryResourceSource::new();
        source.insert(
            "/META-INF/MANIFEST.MF",
            b"Manifest-Version: 1.0\r\nMIDlet-Name: Stalker\r\nSiteURL: http://example\r\n"
                .to_vec(),
        );
        assert_eq!(
            get_app_property(&source, "MIDlet-Name"),
            Some("Stalker".to_string())
        );
        assert_eq!(
            get_app_property(&source, "SiteURL"),
            Some("http://example".to_string())
        );
        assert_eq!(get_app_property(&source, "Absent"), None);
    }

    /// No manifest at all is the same answer as an absent key.
    #[test]
    fn a_missing_manifest_yields_no_property() {
        let source = MemoryResourceSource::new();
        assert_eq!(get_app_property(&source, "SiteURL"), None);
    }

    /// The constructor fills exactly three of the nine registry slots.
    #[test]
    fn the_constructor_publishes_three_screens() {
        let mut source = MemoryResourceSource::new();
        source.insert("/d", vec![0; 4]);
        let mut game = Game::new();
        construct(&mut game, &source);
        assert_eq!(game.ui_layout.loading_screen, Some(ScreenRef::Loading));
        assert_eq!(game.ui_layout.save_slot_screen, Some(ScreenRef::SaveSlot));
        assert_eq!(game.ui_layout.settings_screen, Some(ScreenRef::Settings));
        assert_eq!(game.ui_layout.main_menu_screen, None);
        assert_eq!(game.ui_layout.inventory_controller, None);
    }

    /// `Application.initializeScreens()` invokes eight specific screens. The
    /// already-constructed SaveSlotScreen is not one of them, even though its
    /// inherited initializer would otherwise build a valid-looking table.
    #[test]
    fn initialize_screens_leaves_the_save_slot_back_routes_null() {
        let runtime = routed_runtime();

        assert!(runtime
            .confirmation_dialog
            .secondary_destination_screens_by_context
            .is_some());
        assert!(runtime
            .player_name
            .framed
            .secondary_destination_screens_by_context
            .is_some());
        assert!(runtime
            .information
            .framed
            .secondary_destination_screens_by_context
            .is_some());
        assert!(runtime
            .list_menu
            .framed
            .secondary_destination_screens_by_context
            .is_some());
        assert!(runtime
            .settings
            .framed
            .secondary_destination_screens_by_context
            .is_some());
        assert!(runtime
            .save_slot
            .framed
            .secondary_destination_screens_by_context
            .is_none());
    }

    /// A build without `/i0.png` leaves the splash slot null rather than
    /// failing: `Image.createImage` throws and the class initialiser swallows.
    #[test]
    fn a_missing_splash_leaves_the_slot_empty() {
        let mut source = MemoryResourceSource::new();
        source.insert("/d", vec![0; 4]);
        let mut game = Game::new();
        construct(&mut game, &source);
        assert_eq!(game.resource_manager.images[image_slot::SPLASH], None);
        assert_eq!(game.resource_manager.images.len(), image_slot::COUNT);
    }

    /// GameCanvas's raw PlayerName arm must reach the subclass body, append the
    /// name, and install LoadingScreen context 5. The retail menu never opens
    /// this vestigial screen, so force it exactly as the oracle does.
    #[test]
    fn the_forced_player_name_screen_reaches_its_loading_route() {
        let mut runtime = routed_runtime();
        let clock = stalker_platform::VirtualClock::new(1_000);
        force_show_screen(&mut runtime, ScreenRef::PlayerName, 1, &clock).unwrap();
        let device = |_code| 0;
        let source = MemoryResourceSource::new();
        let mut world = crate::world_state::World::default();
        let mut effects = Vec::new();

        canvas_key_pressed(
            &mut runtime,
            -5,
            &device,
            &source,
            &mut world,
            &mut effects,
            &clock,
        )
        .unwrap();
        assert_eq!(runtime.player_name.editor.name_length, 1);
        assert_eq!(runtime.player_name.editor.name_buffer[0], 60);

        canvas_key_pressed(
            &mut runtime,
            -7,
            &device,
            &source,
            &mut world,
            &mut effects,
            &clock,
        )
        .unwrap();
        assert_eq!(runtime.app.player_count, 1);
        assert_eq!(runtime.app.selected_player_profile_index, 0);
        assert_eq!(runtime.canvas.active_screen, Some(ScreenRef::Loading));
        assert_eq!(
            runtime.app.pending_context,
            crate::loading_screen::loading_context::SAVE_PROFILES_TO_GAMEPLAY
        );

        runtime.loading.resource_action = resource_action::SAVE_PLAYER_PROFILES;
        assert_eq!(
            perform_synchronous_resource_action(&mut runtime).unwrap(),
            Some(LoadingHostAction::PersistPlayerProfiles)
        );
        assert_eq!(runtime.app.player_profiles_record, Some(vec![1, 1, 60]));
    }

    /// SaveSlot overrides the base list activation body. Sending it through
    /// ListMenu directly leaves its zero text-id row inert and loses this route.
    #[test]
    fn the_save_slot_override_selects_and_resumes_gameplay() {
        let mut runtime = routed_runtime();
        let clock = stalker_platform::VirtualClock::new(1_000);
        runtime.canvas.active_screen = Some(ScreenRef::SaveSlot);
        runtime.save_slot.list.item_count = 2;
        runtime.save_slot.list.selected_item_index = 1;
        let device = |_code| 0;
        let source = MemoryResourceSource::new();
        let mut world = crate::world_state::World::default();
        let mut effects = Vec::new();

        canvas_key_pressed(
            &mut runtime,
            -5,
            &device,
            &source,
            &mut world,
            &mut effects,
            &clock,
        )
        .unwrap();

        assert_eq!(runtime.app.selected_player_profile_index, 1);
        assert_eq!(runtime.canvas.active_screen, Some(ScreenRef::Gameplay));
        assert_eq!(
            runtime.app.pending_context,
            crate::main_menu::main_menu_context::RESUME_GAMEPLAY
        );
    }

    /// The profile stream has no null marker. A live null slot is a Java null
    /// dereference, not an empty name silently written by the host.
    #[test]
    fn a_null_live_profile_cannot_be_serialised() {
        let mut runtime = routed_runtime();
        runtime.app.player_count = 1;
        assert_eq!(
            save_player_profiles(&mut runtime),
            Err(JavaError::NullPointer)
        );
        assert_eq!(runtime.app.save_player_profiles_count, 0);
        assert_eq!(runtime.app.player_profiles_record, None);
    }
}
