//! Native Linux host for the recovered game.
//!
//! Bevy provides the **window, event loop and input**. It does not own the GPU
//! or the game-audio policy: `bevy_render` and `bevy_audio` are absent from the
//! dependency tree. The host creates its own `wgpu::Surface` from the raw
//! window handle `bevy_winit` publishes and sends the recovered MMAPI calls to
//! TiMidity/FFplay. That keeps the renderer and audio adapters narrow while the
//! game and Java ME layers retain their original policy.
//!
//! See docs/RUST_PORT.md, and the Phase 0 spike notes in docs/PORT_PROGRESS.md
//! for how this arrangement was verified.

// The screen dispatcher repeatedly reborrows one draw list across mutually
// exclusive virtual-dispatch arms. Keep those boundaries visibly parallel to
// the Java calls instead of letting a style lint choose different spellings.
#![allow(clippy::needless_borrow)]

pub mod app;
pub mod audio;
pub mod campaign;
pub mod frame;
pub mod framebuffer;
pub mod host;
pub mod input;
pub mod present;
pub mod replay;
pub mod scene_bridge;
pub mod screen_render;
pub mod script;
pub mod session;
pub mod textures;
pub mod world_camera;
pub mod world_render;

/// The plugin set the spike found to be minimal.
///
/// `AccessibilityPlugin` is **required** even though nothing here is
/// accessible: `bevy_winit` reads its `AccessibilityRequested` resource during
/// window creation and panics without it.
pub const REQUIRED_PLUGINS: [&str; 5] = [
    "bevy_log::LogPlugin",
    "bevy_a11y::AccessibilityPlugin",
    "bevy_input::InputPlugin",
    "bevy_window::WindowPlugin",
    "bevy_winit::WinitPlugin",
];

/// Which renderer backend the host asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RendererChoice {
    /// The wgpu path, sharing `stalker-gpu`'s shader with the museum.
    Gpu,
    /// The deterministic CPU rasteriser, for tests and headless runs.
    Cpu,
}

/// Parses `--renderer=`, defaulting to the GPU path.
pub fn renderer_choice(arguments: &[String]) -> Result<RendererChoice, String> {
    for argument in arguments {
        if let Some(value) = argument.strip_prefix("--renderer=") {
            return match value {
                "gpu" => Ok(RendererChoice::Gpu),
                "cpu" => Ok(RendererChoice::Cpu),
                other => Err(format!("unknown renderer: {other}")),
            };
        }
    }
    Ok(RendererChoice::Gpu)
}

/// Parses `--jar=` or a bare path.
///
/// The host reads the player's own JAR; nothing is redistributed, and there is
/// no asset conversion step -- the game opens `/d`, `/l0` and the rest exactly
/// as it did on the device.
pub fn archive_path(arguments: &[String]) -> Option<String> {
    for argument in arguments {
        if let Some(value) = argument.strip_prefix("--jar=") {
            return Some(value.to_string());
        }
    }
    arguments
        .iter()
        .find(|argument| argument.ends_with(".jar"))
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gpu_renderer_is_the_default() {
        assert_eq!(renderer_choice(&[]), Ok(RendererChoice::Gpu));
        assert_eq!(
            renderer_choice(&["--renderer=cpu".to_string()]),
            Ok(RendererChoice::Cpu)
        );
        assert_eq!(
            renderer_choice(&["--renderer=gpu".to_string()]),
            Ok(RendererChoice::Gpu)
        );
    }

    /// An unknown renderer is rejected rather than silently defaulted.
    #[test]
    fn an_unknown_renderer_is_an_error() {
        assert!(renderer_choice(&["--renderer=vulkan".to_string()]).is_err());
    }

    #[test]
    fn the_archive_can_be_named_either_way() {
        assert_eq!(
            archive_path(&["--jar=/tmp/Stalker.jar".to_string()]),
            Some("/tmp/Stalker.jar".to_string())
        );
        assert_eq!(
            archive_path(&["/tmp/Stalker.jar".to_string()]),
            Some("/tmp/Stalker.jar".to_string())
        );
        assert_eq!(archive_path(&["--renderer=cpu".to_string()]), None);
    }

    /// The accessibility plugin is in the list, and why.
    #[test]
    fn the_plugin_set_includes_accessibility() {
        assert!(REQUIRED_PLUGINS.contains(&"bevy_a11y::AccessibilityPlugin"));
        assert_eq!(REQUIRED_PLUGINS.len(), 5);
        assert!(
            !REQUIRED_PLUGINS
                .iter()
                .any(|plugin| plugin.contains("render")),
            "bevy_render must stay out of the tree"
        );
    }
}
