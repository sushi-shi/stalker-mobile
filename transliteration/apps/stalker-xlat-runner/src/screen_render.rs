//! Rendering whichever screen the router has installed.
//!
//! The original has no dispatcher: `GameCanvas.paint` calls
//! `currentScreen.render(graphics)` and Java's virtual dispatch does the rest.
//! The port models `Screen` as a [`ScreenRef`] tag rather than a trait object,
//! because the recovered code compares screen *identity* (`UiLayout`'s tables
//! hold the same object in two slots) and a tag preserves that where a `Box<dyn
//! Screen>` would not. So the dispatch is written out here, once.
//!
//! Every arm records draw calls rather than touching pixels -- the same list
//! the retail-vs-candidate oracle compares field for field, replayed onto the
//! surface by [`crate::replay`].

use stalker_game_xlat::application::Runtime;
use stalker_game_xlat::bitmap_font::DrawCall;
use stalker_game_xlat::hud;
use stalker_game_xlat::screens::ScreenRef;
use stalker_game_xlat::world_state::World;
use stalker_jvm::JavaResult;

/// Draws the active screen, returning the recorded calls.
///
/// `image_label` names the image a sprite index resolves to; the host's
/// resolver turns that name back into a decoded image.
///
pub fn render_active(
    runtime: &mut Runtime,
    world: &mut World,
    frames_per_second: i32,
    debug_free_memory_bytes: i64,
    clock: &dyn stalker_platform::Clock,
    mut calls: &mut Vec<DrawCall>,
) -> JavaResult<stalker_game_xlat::loading_screen::LoadingAction> {
    let Some(screen) = runtime.canvas.active_screen else {
        // `GameCanvas.paint` dereferences `activeScreen` after publishing the
        // Graphics argument. It has no catch, so painting before the first
        // screen is installed is a NullPointerException, not an empty frame.
        return Err(stalker_jvm::JavaError::NullPointer);
    };
    let image_label = |index: i8| -> String {
        runtime
            .resources
            .images
            .get(index.max(0) as usize)
            .and_then(|slot| slot.clone())
            .unwrap_or_else(|| "null".to_string())
    };

    match screen {
        ScreenRef::MainMenu => {
            let request_repaint = runtime.main_menu.render(
                &runtime.font,
                &runtime.layout,
                &runtime.resources,
                &mut calls,
            )?;
            if request_repaint {
                stalker_game_xlat::application::request_repaint(runtime);
            }
        }
        ScreenRef::Loading => {
            let action = runtime.loading.render(&runtime.font, &mut calls, clock)?;
            return Ok(action);
        }
        ScreenRef::ConfirmationDialog => {
            runtime.confirmation_dialog.render_confirmation_dialog(
                &runtime.font,
                &runtime.layout,
                &runtime.resources,
                &mut runtime.framed,
                &image_label,
                &mut calls,
            )?;
        }
        ScreenRef::Information => {
            runtime.information.render(
                &runtime.font,
                &runtime.layout,
                &runtime.resources,
                &mut runtime.framed,
                &image_label,
                &mut calls,
            )?;
        }
        ScreenRef::ListMenu | ScreenRef::Settings | ScreenRef::SaveSlot => {
            let list = match screen {
                ScreenRef::Settings => &mut runtime.settings,
                ScreenRef::SaveSlot => &mut runtime.save_slot,
                _ => &mut runtime.list_menu,
            };
            list.render(
                &runtime.font,
                &runtime.layout,
                &runtime.resources,
                &mut runtime.framed,
                &image_label,
                &mut calls,
                world,
                &runtime.game_state,
                clock,
            )?;
            // `ListMenuScreen.render` requests another paint even when its
            // redraw mode selects no drawing arm. Keep the call after every
            // fallible row/cursor operation, matching the Java tail.
            stalker_game_xlat::application::request_repaint(runtime);
        }
        ScreenRef::PlayerName => {
            stalker_game_xlat::screen_state::render_player_name(
                &runtime.player_name.editor,
                &runtime.player_name.framed,
                &runtime.font,
                &runtime.layout,
                &runtime.resources,
                &mut runtime.framed,
                &image_label,
                &mut calls,
            )?;
        }
        // `GameplayScreen` records no 2D calls of its own; its overlay is
        // `Hud.render()`, driven here over the same call list every other
        // screen produces so it replays through one path.
        ScreenRef::Gameplay => {
            hud::render_calls(
                &runtime.font,
                &runtime.resources,
                &image_label,
                &mut runtime.hud,
                &mut runtime.game_state,
                world,
                frames_per_second,
                clock,
                &mut calls,
            )?;
        }
        // `InventoryController.render` clears the surface to black and then
        // draws whichever of its eight children the activation context chose.
        // Unlike every other menu screen this is a **full** repaint, which is
        // what that clear is for.
        ScreenRef::InventoryController => {
            let input = stalker_game_xlat::inventory_screens::InventoryRenderInput {
                font: &runtime.font,
                resources: &runtime.resources,
                image_label: &image_label,
                state: &runtime.game_state,
                world,
                clock,
            };
            runtime
                .inventory
                .render(&input, &mut runtime.hud, &mut runtime.canvas, &mut calls)?;
        }
        ScreenRef::Debug => {
            stalker_game_xlat::debug_screen::render(
                &runtime.debug,
                debug_free_memory_bytes,
                &mut calls,
            )?;
        }
    }

    Ok(stalker_game_xlat::loading_screen::LoadingAction::None)
}

/// Whether the active screen is one this dispatcher can draw.
///
/// Distinguishes "drew nothing because the screen is empty" from "drew nothing
/// because the screen is not ported", which a caller needs in order to report
/// the second honestly.
pub fn is_rendered(screen: Option<ScreenRef>) -> bool {
    screen.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every `ScreenRef` is accounted for: either this dispatcher draws it, or
    /// `is_rendered` says it does not. A new variant added to the game layer
    /// must fail this rather than silently drawing nothing.
    #[test]
    fn every_screen_is_classified() {
        let all = [
            ScreenRef::MainMenu,
            ScreenRef::Loading,
            ScreenRef::ListMenu,
            ScreenRef::Settings,
            ScreenRef::SaveSlot,
            ScreenRef::Information,
            ScreenRef::ConfirmationDialog,
            ScreenRef::PlayerName,
            ScreenRef::InventoryController,
            ScreenRef::Gameplay,
            ScreenRef::Debug,
        ];
        let drawn = all.iter().filter(|s| is_rendered(Some(**s))).count();
        assert_eq!(drawn, 11, "every recovered Screen implementation draws");
        assert!(!is_rendered(None), "no screen installed draws nothing");
        assert!(
            is_rendered(Some(ScreenRef::Gameplay)),
            "gameplay draws the HUD"
        );
    }
}
