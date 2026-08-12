//! The Bevy host application.
//!
//! Bevy provides the window, the event loop and keyboard input; it does **not**
//! provide the GPU. `bevy_render` is absent from the dependency tree, so the
//! surface is created here from the raw handle `bevy_winit` publishes and
//! driven by [`crate::host::Presenter`].
//!
//! The schedule is three systems in `Update`:
//!
//! 1. `create_presenter` -- runs once, as soon as the window has a raw handle.
//! 2. `pump_input` -- Bevy key state into the ported `InputState`.
//! 3. `pump_platform_requests` -- deliver a game-owned `platformRequest`.
//! 4. `pump_midlet_shutdown` -- turn a game-owned `notifyDestroyed` into host
//!    termination.
//! 5. `pump_frame` -- one `render_frame`, then upload and blit.
//!
//! They are ordered, because a frame drawn before the surface exists would be
//! dropped and a frame drawn before input is read would be one frame stale.

use bevy_a11y::AccessibilityPlugin;
use bevy_app::{App, Startup, Update};
use bevy_ecs::prelude::*;
use bevy_input::prelude::*;
use bevy_input::InputPlugin;
use bevy_log::LogPlugin;
use bevy_window::{
    AppLifecycle, PrimaryWindow, RawHandleWrapper, Window, WindowCloseRequested, WindowOccluded,
    WindowPlugin, WindowResolution,
};
use bevy_winit::{WinitPlugin, WinitSettings};
use std::sync::Arc;

use crate::framebuffer::{LOGICAL_HEIGHT, LOGICAL_WIDTH};
use crate::host::Presenter;
use crate::input::HostKey;
use crate::session::{Canvas, Session};

/// The default window scale. Three device pixels per game pixel is legible on
/// a modern display without exceeding a small laptop screen.
pub const DEFAULT_SCALE: u32 = 3;

/// The event loop must keep polling game-owned deadlines even when LCDUI has
/// no repaint queued. Bevy's game profile is continuous while focused and
/// wakes at 60 Hz while unfocused; make that an explicit host choice rather
/// than relying on a dependency default.
fn host_winit_settings() -> WinitSettings {
    WinitSettings::game()
}

/// The archive the session opens, and the canvas it draws at.
#[derive(Resource, Debug, Clone)]
pub struct HostConfig {
    pub archive: std::path::PathBuf,
    pub canvas: Canvas,
    /// `--location=<n>`: start gameplay on that level instead of at the menu.
    /// A debugging affordance -- see `Session::enter_gameplay_at`.
    pub start_location: Option<i32>,
}

/// Native implementation of `MIDlet.platformRequest`.
///
/// Kept behind a tiny boundary so production uses the desktop URL handler while
/// behavior tests can prove the exact request without opening a browser.
pub trait PlatformRequestBackend: Send + Sync + 'static {
    fn open_url(&self, url: &str) -> Result<(), String>;
}

#[derive(Resource, Clone)]
struct HostPlatformRequests {
    backend: Arc<dyn PlatformRequestBackend>,
}

struct DesktopPlatformRequests;

impl PlatformRequestBackend for DesktopPlatformRequests {
    fn open_url(&self, url: &str) -> Result<(), String> {
        std::process::Command::new("xdg-open")
            .arg(url)
            .spawn()
            .map(|_| ())
            .map_err(|error| format!("xdg-open {url}: {error}"))
    }
}

/// Marks the presenter as attempted, so a failure is reported once rather than
/// every frame.
#[derive(Resource, Default)]
struct PresenterState {
    attempted: bool,
}

/// Host acknowledgement of LCDUI's coalesced repaint queue.
///
/// This is an event cursor, not a mirror of game state: the game owns the
/// monotonically wrapping request count, while the host records only which
/// batch it has already delivered to `Canvas.paint`.
#[derive(Resource, Default)]
struct HostRepaintState {
    consumed_request_count: i32,
}

impl HostRepaintState {
    fn take(&mut self, requested: i32) -> bool {
        if self.consumed_request_count == requested {
            return false;
        }
        self.consumed_request_count = requested;
        true
    }
}

/// Delivers either one coalesced LCDUI repaint batch or the suspended startup
/// paint once its timer is due.
///
/// The latter is deliberately not represented by another repaint count: on the
/// handset `LoadingScreen.render` has not returned, but is yielding inside its
/// timer loop. The native event loop temporarily returns to remain responsive,
/// then resumes that same logical call from the timer's authoritative state.
fn pump_due_frame(session: &mut Session, repaint: &mut HostRepaintState) -> bool {
    let requested = session.runtime().canvas.repaint_count;
    if repaint.take(requested) || session.startup_continuation_due() {
        session.frame();
        true
    } else {
        false
    }
}

/// Host acknowledgement that `Application.destroyApp` has run for the close
/// request. Winit can emit the request repeatedly while the window is being
/// torn down; the MIDlet callback belongs to the application lifetime, not to
/// every copy of that platform message.
#[derive(Resource, Default)]
struct HostLifecycleState {
    destroyed: bool,
    platform_requests_handled: i32,
}

/// Every desktop key the host forwards, paired with its Bevy code.
///
/// Written as a table rather than a `match` so the set is enumerable: the test
/// below walks it, and adding a key cannot silently miss the input pump.
pub const KEY_BINDINGS: &[(KeyCode, HostKey)] = &[
    (KeyCode::ArrowUp, HostKey::Up),
    (KeyCode::ArrowDown, HostKey::Down),
    (KeyCode::ArrowLeft, HostKey::Left),
    (KeyCode::ArrowRight, HostKey::Right),
    // A desktop layout around WASD, on top of the device cluster. The handset
    // put every action on the keypad, which has no desktop muscle memory, so
    // each of these aliases the digit the game already reads: nothing new is
    // introduced, the same `handleGameplayInput` arms run.
    (KeyCode::KeyW, HostKey::Up),
    (KeyCode::KeyS, HostKey::Down),
    (KeyCode::KeyA, HostKey::Left),
    (KeyCode::KeyD, HostKey::Right),
    // The two soft keys: pause menu on the left, map/weapon toggle on the right.
    (KeyCode::KeyQ, HostKey::Backspace),
    (KeyCode::KeyE, HostKey::Escape),
    // `reloadWeapon(currentWeaponSlot)`.
    (KeyCode::KeyR, HostKey::Digit(1)),
    // `tryEnterAdjacentLevel(currentConnectionIndex)` -- walk through the
    // viewpoint you are standing at.
    (KeyCode::KeyF, HostKey::Digit(0)),
    // The first-aid kit, field before military.
    (KeyCode::KeyH, HostKey::Digit(3)),
    // The L85S scope toggle, which the device puts on `#`.
    (KeyCode::KeyZ, HostKey::Hash),
    (KeyCode::Enter, HostKey::Enter),
    (KeyCode::Space, HostKey::Space),
    (KeyCode::Escape, HostKey::Escape),
    (KeyCode::Backspace, HostKey::Backspace),
    (KeyCode::Digit0, HostKey::Digit(0)),
    (KeyCode::Digit1, HostKey::Digit(1)),
    (KeyCode::Digit2, HostKey::Digit(2)),
    (KeyCode::Digit3, HostKey::Digit(3)),
    (KeyCode::Digit4, HostKey::Digit(4)),
    (KeyCode::Digit5, HostKey::Digit(5)),
    (KeyCode::Digit6, HostKey::Digit(6)),
    (KeyCode::Digit7, HostKey::Digit(7)),
    (KeyCode::Digit8, HostKey::Digit(8)),
    (KeyCode::Digit9, HostKey::Digit(9)),
    (KeyCode::NumpadMultiply, HostKey::Star),
    (KeyCode::Backslash, HostKey::Hash),
];

/// Builds the app. Split from [`run`] so tests can construct it without an
/// event loop.
pub fn build(config: HostConfig) -> App {
    let width = config.canvas.width * DEFAULT_SCALE;
    let height = config.canvas.height * DEFAULT_SCALE;

    let mut app = App::new();
    app.add_plugins((
        LogPlugin::default(),
        // Required even though nothing here is accessible: `bevy_winit` reads
        // `AccessibilityRequested` during window creation and panics without
        // it. See the Phase 0 spike note.
        AccessibilityPlugin,
        InputPlugin,
        WindowPlugin {
            primary_window: Some(Window {
                title: "Stalker".to_string(),
                resolution: WindowResolution::new(width, height),
                ..Default::default()
            }),
            ..Default::default()
        },
        WinitPlugin::default(),
    ))
    .insert_resource(host_winit_settings())
    .insert_resource(config)
    .insert_resource(HostPlatformRequests {
        backend: Arc::new(DesktopPlatformRequests),
    })
    .init_resource::<PresenterState>()
    .init_resource::<HostRepaintState>()
    .init_resource::<HostLifecycleState>()
    .add_systems(Startup, open_session)
    .add_systems(
        Update,
        (
            create_presenter,
            pump_application_lifecycle,
            pump_window_visibility,
            pump_close,
            pump_input,
            pump_platform_requests,
            pump_midlet_shutdown,
            pump_frame,
        )
            .chain(),
    );
    app
}

/// Runs the host. Returns when the window closes.
pub fn run(config: HostConfig) {
    build(config).run();
}

fn open_session(world: &mut World) {
    let config = world.resource::<HostConfig>().clone();
    match Session::open_audible(&config.archive, config.canvas) {
        Ok(mut session) => {
            if let Some(location) = config.start_location {
                session.enter_gameplay_at(location);
            }
            bevy_log::info!("showing {}", session.showing);
            world.insert_non_send(session);
        }
        Err(error) => {
            bevy_log::error!("cannot open the archive: {error}");
            world.write_message(bevy_app::AppExit::error());
        }
    }
}

fn create_presenter(world: &mut World) {
    if world.get_non_send::<Presenter>().is_some() {
        return;
    }
    if world.resource::<PresenterState>().attempted {
        return;
    }

    let mut windows = world.query_filtered::<&RawHandleWrapper, With<PrimaryWindow>>();
    let Ok(handle) = windows.single(world) else {
        // The window is not up yet; try again next frame.
        return;
    };
    let display = handle.get_display_handle();
    let window = handle.get_window_handle();

    let canvas = world.resource::<HostConfig>().canvas;
    let (width, height) = (canvas.width * DEFAULT_SCALE, canvas.height * DEFAULT_SCALE);

    world.resource_mut::<PresenterState>().attempted = true;
    // SAFETY: the handles come from the primary window, which Bevy keeps alive
    // for the whole run; the presenter is dropped with the world.
    match unsafe { Presenter::new(display, window, width, height, canvas.width, canvas.height) } {
        Ok(presenter) => world.insert_non_send(presenter),
        Err(error) => {
            bevy_log::error!("{error}");
            world.write_message(bevy_app::AppExit::error());
        }
    }
}

/// Maps the platform application lifetime onto MIDlet `pauseApp`/`startApp`.
///
/// Bevy sends an initial `WillResume`; the recovered `startApp` correctly does
/// nothing unless a preceding pause armed `resumeRepaintPending`.
fn pump_application_lifecycle(
    mut lifecycle: MessageReader<AppLifecycle>,
    session: Option<NonSendMut<Session>>,
) {
    let Some(mut session) = session else {
        return;
    };
    for event in lifecycle.read() {
        match event {
            AppLifecycle::WillSuspend => session.pause_application(),
            AppLifecycle::WillResume => session.resume_application(),
            AppLifecycle::Idle | AppLifecycle::Running | AppLifecycle::Suspended => {}
        }
    }
}

/// Maps actual visibility changes onto Canvas `hideNotify`/`showNotify`.
/// Focus changes are intentionally absent: MIDP's callback means the canvas is
/// hidden, not merely that another desktop window owns the keyboard focus.
fn pump_window_visibility(
    mut visibility: MessageReader<WindowOccluded>,
    primary: Query<Entity, With<PrimaryWindow>>,
    session: Option<NonSendMut<Session>>,
) {
    let (Ok(primary), Some(mut session)) = (primary.single(), session) else {
        return;
    };
    for event in visibility.read().filter(|event| event.window == primary) {
        if event.occluded {
            session.hide_canvas();
        } else {
            session.show_canvas();
        }
    }
}

/// Runs `Application.destroyApp` while the record store and session still
/// exist. Bevy's default close system despawns the window later in `Last`.
fn pump_close(
    mut requests: MessageReader<WindowCloseRequested>,
    primary: Query<Entity, With<PrimaryWindow>>,
    mut lifecycle: ResMut<HostLifecycleState>,
    session: Option<NonSendMut<Session>>,
) {
    let (Ok(primary), Some(mut session)) = (primary.single(), session) else {
        return;
    };
    if lifecycle.destroyed {
        return;
    }
    if requests.read().any(|request| request.window == primary) {
        session.destroy_application();
        lifecycle.destroyed = true;
    }
}

fn pump_input(
    session: Option<NonSendMut<Session>>,
    keys: Res<ButtonInput<KeyCode>>,
    lifecycle: Res<HostLifecycleState>,
) {
    let Some(mut session) = session else {
        return;
    };
    // `pauseApp`/`hideNotify` already cleared every mapped flag. Do not let a
    // key message delivered later in Bevy's final suspend update latch one
    // again, and do not dispatch anything after `destroyApp`.
    if lifecycle.destroyed || session.runtime().canvas.hidden {
        return;
    }
    for (code, key) in KEY_BINDINGS {
        if keys.just_pressed(*code) {
            session.set_key(*key, true);
        }
        if keys.just_released(*code) {
            session.set_key(*key, false);
        }
    }
}

/// Consumes the MIDlet's own shutdown request.
///
/// Closing the desktop window enters through [`pump_close`] and calls
/// `destroyApp`. The inverse path starts inside the game: MainMenu's EXIT arm
/// calls `destroyApp` and `notifyDestroyed` itself. The translated method
/// records that platform call on `ApplicationState`; this system is the native
/// `MIDlet.notifyDestroyed` consumer that actually terminates the event loop.
fn pump_midlet_shutdown(
    mut exits: MessageWriter<bevy_app::AppExit>,
    mut lifecycle: ResMut<HostLifecycleState>,
    session: Option<NonSend<Session>>,
) {
    let Some(session) = session else {
        return;
    };
    if lifecycle.destroyed || session.runtime().app.notify_destroyed_count == 0 {
        return;
    }
    lifecycle.destroyed = true;
    exits.write(bevy_app::AppExit::Success);
}

/// Delivers every `MIDlet.platformRequest` before a same-frame
/// `notifyDestroyed` closes the application.
fn pump_platform_requests(
    requests: Res<HostPlatformRequests>,
    mut lifecycle: ResMut<HostLifecycleState>,
    session: Option<NonSendMut<Session>>,
) {
    let Some(mut session) = session else {
        return;
    };
    if lifecycle.destroyed {
        return;
    }
    let requested = session.runtime().app.platform_request_count;
    while lifecycle.platform_requests_handled != requested {
        let site_url = session.runtime().layout.site_url.clone();
        let succeeded = match site_url.as_deref() {
            Some(url) => match requests.backend.open_url(url) {
                Ok(()) => true,
                Err(error) => {
                    bevy_log::error!("MIDlet.platformRequest failed: {error}");
                    false
                }
            },
            None => {
                bevy_log::error!("MIDlet.platformRequest failed: SiteURL is absent");
                false
            }
        };
        session.complete_platform_request(succeeded);
        lifecycle.platform_requests_handled = lifecycle.platform_requests_handled.wrapping_add(1);
    }
}

fn pump_frame(
    session: Option<NonSendMut<Session>>,
    presenter: Option<NonSendMut<Presenter>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    lifecycle: Res<HostLifecycleState>,
    mut repaint: ResMut<HostRepaintState>,
) {
    let (Some(mut session), Some(mut presenter)) = (session, presenter) else {
        return;
    };
    // LCDUI does not invoke `Canvas.paint` while the Canvas is hidden. The
    // GameplayScreen guard below Session covers an already-entered paint; this
    // host guard also protects menus and other screens that have no such test.
    if lifecycle.destroyed || session.runtime().canvas.hidden {
        return;
    }
    if let Ok(window) = windows.single() {
        presenter.resize(
            window.resolution.physical_width(),
            window.resolution.physical_height(),
        );
    }
    // A paint can request its successor. Acknowledge the batch that caused
    // this paint before entering it, so a request made from render remains
    // pending for the next Bevy update rather than being swallowed. The
    // startup continuation has no request to acknowledge; `pump_due_frame`
    // resumes it only after its owned timer is due.
    pump_due_frame(&mut session, &mut repaint);
    // Re-presenting retained pixels is harmless and is needed after a surface
    // reconfiguration even when the game did not request another Canvas paint.
    presenter.present(session.pixels());
}

/// The N70 canvas, as a convenience for `main`.
pub const N70_CANVAS: Canvas = Canvas {
    width: LOGICAL_WIDTH,
    height: LOGICAL_HEIGHT,
};

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_winit::UpdateMode;
    use stalker_game_xlat::main_menu::menu_animation_state;
    use stalker_game_xlat::screens::ScreenRef;
    use stalker_platform::RecordStorage;
    use std::sync::Mutex;

    #[derive(Default)]
    struct RecordingPlatformRequests {
        urls: Mutex<Vec<String>>,
    }

    impl PlatformRequestBackend for RecordingPlatformRequests {
        fn open_url(&self, url: &str) -> Result<(), String> {
            self.urls.lock().unwrap().push(url.to_string());
            Ok(())
        }
    }

    /// Every binding maps to a device key code; a binding that produced `None`
    /// would be a key the window swallows.
    #[test]
    fn every_binding_reaches_the_device() {
        for (code, key) in KEY_BINDINGS {
            assert!(
                crate::input::device_key_code(*key).is_some(),
                "{code:?} maps to nothing"
            );
        }
    }

    /// No Bevy key is bound twice, which would make the later binding dead.
    #[test]
    fn no_bevy_key_is_bound_twice() {
        let mut seen: Vec<KeyCode> = KEY_BINDINGS.iter().map(|(code, _)| *code).collect();
        let total = seen.len();
        seen.sort_by_key(|code| format!("{code:?}"));
        seen.dedup();
        assert_eq!(seen.len(), total);
    }

    /// All ten keypad digits are reachable. The game's name editor and its
    /// numeric menus are unusable without them, and it is exactly the kind of
    /// omission that only shows up when someone tries to type.
    #[test]
    fn all_ten_digits_are_bound() {
        for digit in 0..=9u8 {
            assert!(
                KEY_BINDINGS
                    .iter()
                    .any(|(_, key)| *key == HostKey::Digit(digit)),
                "digit {digit} is unbound"
            );
        }
    }

    /// The window opens at an integer multiple of the canvas, so the very first
    /// frame blits without letterboxing.
    #[test]
    fn the_default_window_is_an_exact_integer_fit() {
        let width = N70_CANVAS.width * DEFAULT_SCALE;
        let height = N70_CANVAS.height * DEFAULT_SCALE;
        let (x, y, blit_width, blit_height) =
            crate::present::blit_viewport_for(width, height, N70_CANVAS.width, N70_CANVAS.height);
        assert_eq!((x, y), (0, 0));
        assert_eq!((blit_width, blit_height), (width, height));
    }

    /// A timer continuation cannot wake if the window loop sleeps forever in
    /// the absence of a repaint or input event. Lock the explicit game-loop
    /// policy used by `build`, not merely the current Bevy default.
    #[test]
    fn the_window_loop_polls_deadlines_without_incidental_events() {
        let settings = host_winit_settings();
        assert_eq!(settings.focused_mode, UpdateMode::Continuous);
        assert!(matches!(
            settings.unfocused_mode,
            UpdateMode::Reactive { wait, .. } if wait <= std::time::Duration::from_millis(17)
        ));
    }

    /// The canvas is the device's, not the window's. If these ever coincide by
    /// accident the scaling path stops being exercised.
    #[test]
    fn the_canvas_is_not_the_window_size() {
        assert_eq!(N70_CANVAS.width, 176);
        assert_eq!(N70_CANVAS.height, 208);
        const { assert!(DEFAULT_SCALE > 1) };
    }

    /// LCDUI coalesces any number of outstanding repaint calls into one paint,
    /// but a request made by that paint must remain pending for its successor.
    #[test]
    fn the_host_consumes_repaint_batches_without_swallowing_the_successor() {
        let mut state = HostRepaintState::default();
        assert!(!state.take(0), "no repaint was requested");

        assert!(state.take(3), "three coalesced requests produce one paint");
        assert!(!state.take(3), "the same batch cannot paint twice");

        // This is the count observed after GameplayScreen.render requested its
        // next frame while the preceding paint was executing.
        assert!(state.take(4), "the render-time successor remains pending");
        assert!(!state.take(4));
    }

    /// The real window used to stop after splash paint two: that paint armed
    /// the timer but emitted no new repaint request, while this host consumed
    /// only repaint-count changes. Session-level tests manually supplied the
    /// missing third call and therefore could not see the deadlock. Compose the
    /// actual host decision with the real loading screen and its virtual clock.
    #[test]
    fn the_native_scheduler_resumes_the_startup_splash_without_a_repaint() {
        let archive = std::path::Path::new("../../../_originals/Stalker_ru_nokn70.jar");
        if !archive.exists() {
            eprintln!("skipping: _originals/ not present");
            return;
        }
        let storage = std::env::temp_dir().join(format!(
            "stalker-host-splash-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&storage);
        let mut session =
            Session::open_with_storage(archive, N70_CANVAS, &storage).expect("the archive opens");
        session.use_virtual_clock(0);
        let mut repaint = HostRepaintState::default();

        assert!(pump_due_frame(&mut session, &mut repaint), "first paint");
        assert!(pump_due_frame(&mut session, &mut repaint), "second paint");
        assert_eq!(session.active_screen(), Some(ScreenRef::Loading));
        assert_eq!(session.runtime().loading.startup_paint_count, 2);

        // Screen initialization performed by paint two can coalesce another
        // legitimate repaint. Drain every such request at time zero; none may
        // complete the strict 3000 ms wait, and eventually the queue must be
        // genuinely empty. This is the state in which the window used to
        // remain forever.
        let mut bootstrap_repaints = 0;
        while pump_due_frame(&mut session, &mut repaint) {
            bootstrap_repaints += 1;
            assert!(
                bootstrap_repaints < 8,
                "startup repaint loop did not quiesce"
            );
            assert_eq!(session.active_screen(), Some(ScreenRef::Loading));
            assert_eq!(session.runtime().loading.startup_paint_count, 2);
        }
        assert!(
            bootstrap_repaints > 0,
            "bootstrap emitted its repaint batch"
        );
        let armed_request_count = session.runtime().canvas.repaint_count;

        assert!(
            !pump_due_frame(&mut session, &mut repaint),
            "the strict deadline has not passed"
        );
        assert_eq!(session.runtime().canvas.repaint_count, armed_request_count);

        session.advance_clock(stalker_game_xlat::loading_screen::MINIMUM_SPLASH_MILLIS + 1);
        assert!(
            pump_due_frame(&mut session, &mut repaint),
            "the suspended second paint resumes without a third repaint request"
        );
        assert_eq!(session.active_screen(), Some(ScreenRef::ConfirmationDialog));
        assert_eq!(
            session.runtime().canvas.repaint_count,
            armed_request_count + 1
        );

        drop(session);
        let _ = std::fs::remove_dir_all(storage);
    }

    /// Drive the actual Bevy message systems, not the Session entry points in
    /// isolation. This is the production seam that function-level lifecycle
    /// oracles cannot prove is connected.
    #[test]
    fn bevy_lifecycle_messages_reach_the_midlet_canvas_and_rms() {
        let archive = std::path::Path::new("../../../_originals/Stalker_ru_nokn70.jar");
        if !archive.exists() {
            eprintln!("skipping: _originals/ not present");
            return;
        }
        let storage = std::env::temp_dir().join(format!(
            "stalker-host-lifecycle-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&storage);
        let mut session =
            Session::open_with_storage(archive, N70_CANVAS, &storage).expect("the archive opens");
        session.enter_gameplay_at(0);

        let mut app = App::new();
        app.add_message::<AppLifecycle>()
            .add_message::<WindowOccluded>()
            .add_message::<WindowCloseRequested>()
            .insert_resource(ButtonInput::<KeyCode>::default())
            .init_resource::<HostLifecycleState>()
            .add_systems(
                Update,
                (
                    pump_application_lifecycle,
                    pump_window_visibility,
                    pump_close,
                    pump_input,
                )
                    .chain(),
            );
        let window = app
            .world_mut()
            .spawn((Window::default(), PrimaryWindow))
            .id();
        app.world_mut().insert_non_send(session);

        let pitch_before_suspend = app
            .world()
            .get_non_send::<Session>()
            .unwrap()
            .world()
            .aim_pitch_degrees;
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ArrowUp);
        app.world_mut().write_message(AppLifecycle::WillSuspend);
        app.update();
        {
            let session = app.world().get_non_send::<Session>().unwrap();
            assert!(session.runtime().canvas.hidden);
            assert!(session.runtime().canvas.resume_repaint_pending);
            assert!(session.world().simulation_paused);
        }

        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
        app.world_mut().write_message(AppLifecycle::WillResume);
        app.update();
        {
            let mut session = app.world_mut().get_non_send_mut::<Session>().unwrap();
            assert!(!session.runtime().canvas.hidden);
            assert!(!session.runtime().canvas.resume_repaint_pending);
            assert!(!session.world().simulation_paused);
            session.frame();
            assert_eq!(
                session.world().aim_pitch_degrees,
                pitch_before_suspend,
                "the key delivered after pauseApp re-latched during WillSuspend"
            );
        }

        app.world_mut().write_message(WindowOccluded {
            window,
            occluded: true,
        });
        app.update();
        {
            let session = app.world().get_non_send::<Session>().unwrap();
            assert!(session.runtime().canvas.hidden);
            assert!(session.world().simulation_paused);
        }
        app.world_mut().write_message(WindowOccluded {
            window,
            occluded: false,
        });
        app.update();

        {
            let mut session = app.world_mut().get_non_send_mut::<Session>().unwrap();
            session.runtime_mut().audio.sound_setting = 0;
            session.runtime_mut().audio.vibration_setting = 1;
            session.runtime_mut().app.player_count = 2;
        }
        app.world_mut()
            .write_message(WindowCloseRequested { window });
        app.update();
        {
            let mut session = app.world_mut().get_non_send_mut::<Session>().unwrap();
            assert_eq!(session.runtime().app.notify_destroyed_count, 1);
            session
                .storage()
                .open("qpset", false)
                .expect("qpset exists");
            assert_eq!(
                session.storage().get_record("qpset", 1).expect("record 1"),
                vec![0, 1, 2]
            );
            session.storage().close("qpset").unwrap();
        }

        // Winit may repeat the request while its default `Last` system is
        // tearing the window down. `destroyApp` is an application-lifetime
        // callback and must not save/notify once per duplicate message.
        app.world_mut()
            .write_message(WindowCloseRequested { window });
        app.update();
        assert_eq!(
            app.world()
                .get_non_send::<Session>()
                .unwrap()
                .runtime()
                .app
                .notify_destroyed_count,
            1
        );

        drop(app);
        let _ = std::fs::remove_dir_all(storage);
    }

    /// The menu-owned exit path used to stop at an internal counter: every
    /// translated call ran, but no production host consumer closed the app.
    /// Drive the real boot and raw-key route, then require Bevy's exit message.
    #[test]
    fn the_main_menu_exit_route_terminates_the_native_host() {
        let archive = std::path::Path::new("../../../_originals/Stalker_ru_nokn70.jar");
        if !archive.exists() {
            eprintln!("skipping: _originals/ not present");
            return;
        }
        let storage = std::env::temp_dir().join(format!(
            "stalker-host-menu-exit-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&storage);
        let mut session =
            Session::open_with_storage(archive, N70_CANVAS, &storage).expect("the archive opens");
        session.use_virtual_clock(0);

        // Real fresh-install boot: two splash paints, the strict timer edge,
        // then decline sound to reach the seven-row no-profile main menu.
        session.frame();
        session.frame();
        session.advance_clock(stalker_game_xlat::loading_screen::MINIMUM_SPLASH_MILLIS + 1);
        session.frame();
        session.set_key(HostKey::Backspace, true);
        session.set_key(HostKey::Backspace, false);
        assert_eq!(session.active_screen(), Some(ScreenRef::MainMenu));

        session.runtime_mut().main_menu.selected_index = 6;
        session.runtime_mut().main_menu.animation_state = menu_animation_state::STABLE;
        session.runtime_mut().audio.vibration_setting = 0;
        assert_eq!(
            session.runtime().main_menu.active_destination_contexts()[6],
            3
        );

        let mut app = App::new();
        app.insert_resource(ButtonInput::<KeyCode>::default())
            .init_resource::<HostLifecycleState>()
            .add_systems(Update, (pump_input, pump_midlet_shutdown).chain());
        app.world_mut().insert_non_send(session);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Enter);
        app.update();
        assert_eq!(
            app.world()
                .get_non_send::<Session>()
                .unwrap()
                .active_screen(),
            Some(ScreenRef::ConfirmationDialog)
        );
        assert_eq!(app.should_exit(), None);

        // Confirmation context 3's primary route installs the MainMenu alias
        // with context 10, whose activation is the actual EXIT_APPLICATION arm.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(KeyCode::Enter);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Escape);
        app.update();

        assert_eq!(app.should_exit(), Some(bevy_app::AppExit::Success));
        assert!(app.world().resource::<HostLifecycleState>().destroyed);
        let mut session = app.world_mut().get_non_send_mut::<Session>().unwrap();
        assert_eq!(session.runtime().app.notify_destroyed_count, 2);
        session
            .storage()
            .open("qpset", false)
            .expect("qpset exists");
        assert_eq!(
            session.storage().get_record("qpset", 1).expect("record 1"),
            vec![0, 0, 0]
        );
        session.storage().close("qpset").unwrap();

        drop(app);
        let _ = std::fs::remove_dir_all(storage);
    }

    /// The adjacent menu row must use the JAD-only SiteURL, deliver the request
    /// before shutdown, and retain N70's missing-break resume side effect.
    #[test]
    fn play_more_games_delivers_the_jad_url_before_exiting() {
        let archive = std::path::Path::new("../../../_originals/Stalker_ru_nokn70.jar");
        if !archive.exists() {
            eprintln!("skipping: _originals/ not present");
            return;
        }
        let storage = std::env::temp_dir().join(format!(
            "stalker-host-site-request-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&storage);
        let mut session =
            Session::open_with_storage(archive, N70_CANVAS, &storage).expect("the archive opens");
        session.use_virtual_clock(0);
        session.frame();
        session.frame();
        session.advance_clock(stalker_game_xlat::loading_screen::MINIMUM_SPLASH_MILLIS + 1);
        session.frame();
        session.set_key(HostKey::Backspace, true);
        session.set_key(HostKey::Backspace, false);
        assert_eq!(session.active_screen(), Some(ScreenRef::MainMenu));
        assert_eq!(
            session.runtime().layout.site_url.as_deref(),
            Some("http://wap.igraem.net")
        );
        session.runtime_mut().main_menu.selected_index = 5;
        session.runtime_mut().main_menu.animation_state = menu_animation_state::STABLE;

        let recording = Arc::new(RecordingPlatformRequests::default());
        let mut app = App::new();
        app.insert_resource(ButtonInput::<KeyCode>::default())
            .insert_resource(HostPlatformRequests {
                backend: recording.clone(),
            })
            .init_resource::<HostLifecycleState>()
            .add_systems(
                Update,
                (pump_input, pump_platform_requests, pump_midlet_shutdown).chain(),
            );
        app.world_mut().insert_non_send(session);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Enter);
        app.update();

        assert_eq!(
            recording.urls.lock().unwrap().as_slice(),
            ["http://wap.igraem.net"]
        );
        assert_eq!(app.should_exit(), Some(bevy_app::AppExit::Success));
        let session = app.world().get_non_send::<Session>().unwrap();
        assert_eq!(session.runtime().app.platform_request_count, 1);
        assert_eq!(session.runtime().app.notify_destroyed_count, 1);
        assert_eq!(
            session.active_screen(),
            Some(ScreenRef::Gameplay),
            "the N70 OPEN_SITE arm falls through to resumeGameplay"
        );

        drop(app);
        let _ = std::fs::remove_dir_all(storage);
    }
}
