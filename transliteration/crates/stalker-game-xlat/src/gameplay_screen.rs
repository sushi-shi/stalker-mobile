//! `GameplayScreen`, transliterated.
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.
//!
//! On N70 this is a thin facade: it owns no gameplay state, and its whole job
//! is to sequence one frame. (The custom-general and custom-low lineages have a
//! 40-field gallery-shooter engine under the same name; that is separate work.)

use crate::world_mode::WorldMode;

/// What one frame did, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameStep {
    GameStateUpdate,
    UpdateWorld,
    DrawWorld,
    HudRender,
}

/// The world modes that get a world update and draw.
///
/// **Four modes are excluded**: `WORLD_MAP`, `DIALOGUE`, `OPENING_NARRATIVE`
/// and `LEGACY_LOAD_ALIAS`. The first three draw their own full-screen content
/// through the HUD, so the 3D world is skipped entirely while they are up.
pub fn world_is_drawn(mode: WorldMode) -> bool {
    matches!(
        mode,
        WorldMode::Playing
            | WorldMode::SublevelConnection
            | WorldMode::LoadLocation
            | WorldMode::LoadRequested
            | WorldMode::FinalizeSublevelConnection
            | WorldMode::Ending
            | WorldMode::Death
    )
}

/// Where a frame threw, for the `catch` below.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameFault {
    None,
    InGameStateUpdate,
    InUpdateWorld,
    InDrawWorld,
    InHudRender,
}

/// `updateAndRenderFrame()`.
///
/// **The `catch (Exception)` swallows and abandons the rest of the frame.**
/// That is what makes an exception thrown deep in the update -- the recovered
/// `setPerspective` with a zero aspect ratio being the known case -- silently
/// skip the remaining simulation *and* the HUD, rather than crashing. An
/// update fault before drawing leaves the retained surface unchanged.
///
/// The catch does not roll back mutations or graphics calls already completed
/// before the exception; the host must retain those prefixes while skipping
/// later work. `resumeRepaintPending` short-circuits before any of it, so a
/// frame issued while the canvas is still coming back from a suspend does
/// nothing.
pub fn update_and_render_frame(
    mode: WorldMode,
    resume_repaint_pending: bool,
    fault: FrameFault,
    steps: &mut Vec<FrameStep>,
) -> bool {
    if resume_repaint_pending {
        return false;
    }
    if fault == FrameFault::InGameStateUpdate {
        return true;
    }
    steps.push(FrameStep::GameStateUpdate);
    if world_is_drawn(mode) {
        if fault == FrameFault::InUpdateWorld {
            return true;
        }
        steps.push(FrameStep::UpdateWorld);
        if fault == FrameFault::InDrawWorld {
            return true;
        }
        steps.push(FrameStep::DrawWorld);
    }
    if fault == FrameFault::InHudRender {
        return true;
    }
    steps.push(FrameStep::HudRender);
    true
}

/// Which modes cannot complete a frame when no level and no dialogue are
/// loaded.
///
/// Derived rather than tabulated: a mode faults if its `advanceWorldMode` arm
/// builds level geometry (`LOAD_LOCATION` calls `loadLocation`,
/// `FINALIZE_SUBLEVEL_CONNECTION` calls `instantiateSublevelRuntime`), or if it
/// is `DIALOGUE`, whose `handleDialogueInput` reads the choice layout inside
/// `GameState.update` before the world half is even reached.
///
/// Every other mode completes: the frame's `catch` is never entered, so the HUD
/// paints.
pub fn frame_faults_without_world(mode: WorldMode) -> FrameFault {
    use crate::world_mode::{advance_world_mode_recording, Effect, WorldModeState};
    if mode == WorldMode::Dialogue {
        return FrameFault::InGameStateUpdate;
    }
    let mut state = WorldModeState {
        world_mode: mode,
        ..Default::default()
    };
    advance_world_mode_recording(&mut state, 100, 0, &mut false)
        .expect("default diagnostic World has valid arrays");
    let needs_geometry = state.effects.iter().any(|effect| {
        matches!(
            effect,
            Effect::LoadLocation(_) | Effect::InstantiateSublevelRuntime(_)
        )
    });
    if needs_geometry {
        FrameFault::InUpdateWorld
    } else {
        FrameFault::None
    }
}

/// `GameplayScreen`.
///
/// The single field is **write-only**: the constructor sets it to 8 and nothing
/// ever reads it. The constructor also allocates a `Random` and three
/// `IntervalTimer`s and discards all four, and the static initialiser allocates
/// and discards an `ArithmeticException`. All five are preserved as facts about
/// the original rather than given an invented purpose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameplayScreen {
    pub constructor_byte8_artifact: i8,
}

impl GameplayScreen {
    pub fn new(
        debug: &mut crate::debug_screen::DebugRegistry,
    ) -> Result<Self, stalker_jvm::JavaError> {
        // Java also allocates and discards a default-seeded Random here. Its
        // CLDC seed source is not observable by the game: PlatformUtil's sole
        // retained Random was already constructed with an explicit wall-clock
        // seed. Keep that allocation as an explicit audited adaptation rather
        // than inventing a seed for it.
        let _ = crate::interval_timer::IntervalTimer::new(true, 10);
        let _ = crate::interval_timer::IntervalTimer::with_report(true, false, 100);
        let _ = crate::interval_timer::IntervalTimer::new(false, 100);
        let screen = Self {
            constructor_byte8_artifact: 8,
        };
        debug.get_or_create("timers")?;
        Ok(screen)
    }

    /// `initialize()` -- the interface hook is present and intentionally empty.
    pub fn initialize(&mut self) {}

    /// `keyPressed(int)` -- empty. Gameplay input is polled by `GameState`,
    /// not delivered by the screen.
    pub fn key_pressed(&mut self, _action: i32) {}

    /// `activate(byte)` -- always true.
    pub fn activate(&mut self, _context: i8) -> bool {
        true
    }

    /// The second statement of `render(Graphics)`, after the host-driven
    /// `updateAndRenderFrame`: request the successor paint synchronously.
    pub fn request_successor_frame(&self, canvas: &mut crate::game_canvas::GameCanvasState) {
        crate::game_canvas::repaint(canvas);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Four modes never draw the world.
    #[test]
    fn four_modes_skip_the_world_entirely() {
        let skipped: Vec<WorldMode> = [
            WorldMode::LoadRequested,
            WorldMode::LoadLocation,
            WorldMode::SublevelConnection,
            WorldMode::Playing,
            WorldMode::LegacyLoadAlias,
            WorldMode::Death,
            WorldMode::WorldMap,
            WorldMode::Dialogue,
            WorldMode::Ending,
            WorldMode::FinalizeSublevelConnection,
            WorldMode::OpeningNarrative,
        ]
        .into_iter()
        .filter(|mode| !world_is_drawn(*mode))
        .collect();
        assert_eq!(
            skipped,
            vec![
                WorldMode::LegacyLoadAlias,
                WorldMode::WorldMap,
                WorldMode::Dialogue,
                WorldMode::OpeningNarrative,
            ]
        );
    }

    /// A normal frame runs four steps in a fixed order.
    #[test]
    fn a_playing_frame_runs_every_step() {
        let mut steps = Vec::new();
        assert!(update_and_render_frame(
            WorldMode::Playing,
            false,
            FrameFault::None,
            &mut steps
        ));
        assert_eq!(
            steps,
            vec![
                FrameStep::GameStateUpdate,
                FrameStep::UpdateWorld,
                FrameStep::DrawWorld,
                FrameStep::HudRender,
            ]
        );
    }

    /// A skipped-world frame still updates and still draws the HUD.
    #[test]
    fn a_dialogue_frame_updates_and_draws_the_hud_only() {
        let mut steps = Vec::new();
        update_and_render_frame(WorldMode::Dialogue, false, FrameFault::None, &mut steps);
        assert_eq!(
            steps,
            vec![FrameStep::GameStateUpdate, FrameStep::HudRender]
        );
    }

    /// A pending resume abandons the frame before anything runs.
    #[test]
    fn a_pending_resume_skips_the_whole_frame() {
        let mut steps = Vec::new();
        assert!(!update_and_render_frame(
            WorldMode::Playing,
            true,
            FrameFault::None,
            &mut steps
        ));
        assert!(steps.is_empty());
    }

    /// An exception anywhere abandons the remainder -- including the HUD, so a
    /// faulting frame draws nothing at all.
    #[test]
    fn a_fault_abandons_the_rest_of_the_frame_including_the_hud() {
        for (fault, expected) in [
            (FrameFault::InGameStateUpdate, vec![]),
            (FrameFault::InUpdateWorld, vec![FrameStep::GameStateUpdate]),
            (
                FrameFault::InDrawWorld,
                vec![FrameStep::GameStateUpdate, FrameStep::UpdateWorld],
            ),
        ] {
            let mut steps = Vec::new();
            update_and_render_frame(WorldMode::Playing, false, fault, &mut steps);
            assert_eq!(steps, expected, "{fault:?}");
            assert!(
                !steps.contains(&FrameStep::HudRender),
                "the HUD is skipped too"
            );
        }
    }

    /// Exactly three modes cannot finish a frame without game data.
    #[test]
    fn three_modes_fault_without_a_loaded_world() {
        let faulting: Vec<WorldMode> = [
            WorldMode::LoadRequested,
            WorldMode::LoadLocation,
            WorldMode::SublevelConnection,
            WorldMode::Playing,
            WorldMode::LegacyLoadAlias,
            WorldMode::Death,
            WorldMode::WorldMap,
            WorldMode::Dialogue,
            WorldMode::Ending,
            WorldMode::FinalizeSublevelConnection,
            WorldMode::OpeningNarrative,
        ]
        .into_iter()
        .filter(|mode| frame_faults_without_world(*mode) != FrameFault::None)
        .collect();
        assert_eq!(
            faulting,
            vec![
                WorldMode::LoadLocation,
                WorldMode::Dialogue,
                WorldMode::FinalizeSublevelConnection,
            ]
        );
    }

    /// The write-only byte and the four discarded allocations.
    #[test]
    fn the_constructor_artifacts_are_preserved() {
        let mut debug = crate::debug_screen::DebugRegistry::default();
        let screen = GameplayScreen::new(&mut debug).unwrap();
        assert_eq!(screen.constructor_byte8_artifact, 8);
        assert_eq!(debug.titles, ["timers"]);
    }

    /// The screen ignores every key and accepts every context.
    #[test]
    fn the_screen_is_inert_to_input() {
        let mut debug = crate::debug_screen::DebugRegistry::default();
        let mut screen = GameplayScreen::new(&mut debug).unwrap();
        let before = screen.clone();
        for action in -8..12 {
            screen.key_pressed(action);
        }
        assert_eq!(screen, before);
        for context in -2..10i8 {
            assert!(screen.activate(context));
        }
    }
}
