//! The frame loop, wired end to end.
//!
//! This is `GameplayScreen.updateAndRenderFrame` driven against real surfaces:
//! the ported world-mode state machine decides what a frame does, `drawWorld`
//! clears and renders the 3D half through the JSR-184 rasteriser, and the HUD
//! draws its 2D overlay onto the **same** framebuffer -- exactly the single
//! LCDUI surface the device composites into.
//!
//! Everything here is deterministic and headless, so a frame can be digested
//! and compared without a window.

use stalker_game_xlat::gameplay_screen::{update_and_render_frame, FrameFault, FrameStep};
use stalker_game_xlat::world_state::World;
use stalker_game_xlat::world_updates::{draw_world, DrawWorldStep};
use stalker_me::lcdui::{Framebuffer, Graphics};
use stalker_me::m3g::sampler::TextureUnit;
use stalker_me::m3g::{fill_triangle_textured, ClipVertex, DepthBuffer, RasterState};

/// One frame's worth of surfaces.
pub struct FrameSurfaces {
    pub color: Framebuffer,
    pub depth: DepthBuffer,
}

impl FrameSurfaces {
    pub fn new(width: i32, height: i32) -> Self {
        Self {
            color: Framebuffer::new(width, height),
            depth: DepthBuffer::new(width, height),
        }
    }
}

/// What one frame actually did, for comparison and for tests.
#[derive(Debug, Clone, PartialEq)]
pub struct FrameOutcome {
    /// The frame-loop steps `updateAndRenderFrame` reached.
    pub steps: Vec<FrameStep>,
    /// The `drawWorld` steps, when the world half ran at all.
    pub world_steps: Vec<DrawWorldStep>,
    /// Triangles the rasteriser wrote pixels for.
    pub triangles_drawn: u32,
    /// Pixels the 3D half wrote.
    pub pixels_written: u32,
    /// A digest of the finished surface.
    pub digest: u64,
}

/// Geometry to draw this frame, already in clip space.
///
/// The real source is the M3G scene graph via `Graphics3D::render`; taking
/// prepared triangles here keeps the loop testable without a loaded level,
/// which is the same boundary `loadLocation` runs into.
pub type ClipTriangle = [ClipVertex; 3];

/// One submesh's worth of drawing: its triangles under its own state.
///
/// The state is **per submesh**, not per frame. Culling, blending, the depth
/// pair and the alpha cutoff are recovered per-material facts, and one loaded
/// section mixes opaque scenery, `CULL_NONE` foliage, threshold-cut sprites and
/// additive effects. Collapsing them onto the first material's state is what
/// makes additive effects opaque and sky planes vanish.
pub struct WorldDraw<'a> {
    pub raster: RasterState,
    /// The texturing unit bound to this submesh's appearance, if any.
    pub texture: Option<TextureUnit<'a>>,
    pub triangles: &'a [ClipTriangle],
}

impl<'a> WorldDraw<'a> {
    /// An untextured batch under the default raster state.
    pub fn untextured(triangles: &'a [ClipTriangle]) -> Self {
        Self {
            raster: RasterState::default(),
            texture: None,
            triangles,
        }
    }
}

/// Draws whichever screen is installed onto the retained framebuffer.
///
/// `GameCanvas.paint` is one line -- `activeScreen.render(graphics)` -- and only
/// `GameplayScreen`'s implementation reaches the world. Every other screen draws
/// 2D calls onto the **same LCDUI surface as the previous paint**, which is what
/// makes a partial redraw legal: `ListMenuScreen.render`'s rows-only mode clips
/// to the cursor gutter and repaints nothing else, and `InformationScreen`
/// clips to its content rectangle. Clearing the surface first, or compositing a
/// world behind it, leaves those screens as a bar of black over whatever the
/// clip did not cover.
pub fn render_screen_frame(
    surfaces: &mut FrameSurfaces,
    screen: impl FnOnce(&mut Graphics<'_>),
) -> FrameOutcome {
    {
        let mut graphics = Graphics::new(&mut surfaces.color);
        screen(&mut graphics);
    }
    FrameOutcome {
        steps: Vec::new(),
        world_steps: Vec::new(),
        triangles_drawn: 0,
        pixels_written: 0,
        digest: surfaces.color.fnv1a64(),
    }
}

/// Drives one frame.
///
/// The order is the device's and is not negotiable: simulate, then the world,
/// then the HUD on top of it. A fault abandons the remaining operations, but
/// Java does not roll back draw calls already issued before that fault.
pub fn render_frame(
    surfaces: &mut FrameSurfaces,
    world: &World,
    resume_repaint_pending: bool,
    geometry: &[WorldDraw<'_>],
    hud: impl FnOnce(&mut Graphics<'_>),
) -> FrameOutcome {
    render_frame_with_fault(
        surfaces,
        world.world_mode,
        world,
        resume_repaint_pending,
        FrameFault::None,
        geometry,
        hud,
    )
}

/// The same sequencer with an explicitly injected exception location.
///
/// Production has already run the real update before it reaches this layer.
/// It supplies `InHudRender` when call recording stopped on a real HUD error so
/// the prefix emitted before the exception is still replayed. Tests also use
/// this helper to prove the Java catch semantics without deriving an exception
/// from the world-mode enum. In particular, `DIALOGUE` is not itself an
/// exception. `frame_world_mode` is the value GameplayScreen's outer `if`
/// observed before `World.updateWorld`; `world.world_mode` remains the possibly
/// changed value that the nested `World.drawWorld` guard observes afterwards.
pub(crate) fn render_frame_with_fault(
    surfaces: &mut FrameSurfaces,
    frame_world_mode: stalker_game_xlat::world_mode::WorldMode,
    world: &World,
    resume_repaint_pending: bool,
    fault: FrameFault,
    geometry: &[WorldDraw<'_>],
    hud: impl FnOnce(&mut Graphics<'_>),
) -> FrameOutcome {
    let mut steps = Vec::new();
    update_and_render_frame(frame_world_mode, resume_repaint_pending, fault, &mut steps);

    let mut world_steps = Vec::new();
    let mut triangles_drawn = 0;
    let mut pixels_written = 0;

    if steps.contains(&FrameStep::DrawWorld) {
        draw_world(world, &mut world_steps);
        let filled_background = world_steps
            .iter()
            .any(|step| matches!(step, DrawWorldStep::FillRect { .. }));
        {
            let mut graphics = Graphics::new(&mut surfaces.color);
            for step in &world_steps {
                match *step {
                    DrawWorldStep::SetClip {
                        x,
                        y,
                        width,
                        height,
                    } => graphics.set_clip(x, y, width, height),
                    DrawWorldStep::SetColor(color) => graphics.set_color(color),
                    DrawWorldStep::FillRect {
                        x,
                        y,
                        width,
                        height,
                    } => graphics.fill_rect(x, y, width, height),
                    _ => {}
                }
            }
        }
        if filled_background {
            surfaces.depth.clear();
        }
        if world_steps.contains(&DrawWorldStep::Render) {
            for batch in geometry {
                for triangle in batch.triangles {
                    let written = fill_triangle_textured(
                        &mut surfaces.color,
                        &mut surfaces.depth,
                        &batch.raster,
                        *triangle,
                        batch.texture.as_ref(),
                    );
                    if written > 0 {
                        triangles_drawn += 1;
                        pixels_written += written;
                    }
                }
            }
        }
    }

    if steps.contains(&FrameStep::HudRender) || fault == FrameFault::InHudRender {
        let mut graphics = Graphics::new(&mut surfaces.color);
        hud(&mut graphics);
    }

    FrameOutcome {
        steps,
        world_steps,
        triangles_drawn,
        pixels_written,
        digest: surfaces.color.fnv1a64(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::framebuffer::{LOGICAL_HEIGHT, LOGICAL_WIDTH};
    use stalker_game_xlat::world_mode::WorldMode;

    fn surfaces() -> FrameSurfaces {
        FrameSurfaces::new(LOGICAL_WIDTH as i32, LOGICAL_HEIGHT as i32)
    }

    fn world(mode: WorldMode, background_argb: u32) -> World {
        World {
            world_mode: mode,
            background_color: (background_argb & 0x00FF_FFFF) as i32,
            ..World::default()
        }
    }

    fn triangle(argb: u32, z: f32) -> ClipTriangle {
        let at = |x: f32, y: f32| ClipVertex::new([x, y, z, 1.0], argb);
        [at(-0.8, -0.8), at(0.8, -0.8), at(0.0, 0.8)]
    }

    /// A playing frame simulates, draws the world, then the HUD -- and pixels
    /// actually land.
    #[test]
    fn a_playing_frame_produces_pixels() {
        let mut surfaces = surfaces();
        let outcome = render_frame(
            &mut surfaces,
            &world(WorldMode::Playing, 0xFF10_2030),
            false,
            &[WorldDraw::untextured(&[triangle(0xFFFF_0000, 0.0)])],
            |graphics| {
                graphics.set_color(0x00FF00);
                graphics.fill_rect(0, 0, 16, 8);
            },
        );

        assert_eq!(
            outcome.steps,
            vec![
                FrameStep::GameStateUpdate,
                FrameStep::UpdateWorld,
                FrameStep::DrawWorld,
                FrameStep::HudRender,
            ]
        );
        assert_eq!(outcome.triangles_drawn, 1);
        assert!(outcome.pixels_written > 0, "the triangle covered pixels");

        // The background, the triangle and the HUD rect are all present.
        assert!(surfaces.color.pixels.contains(&0xFF10_2030), "background");
        assert!(surfaces.color.pixels.contains(&0xFFFF_0000), "geometry");
        assert!(surfaces.color.pixels.contains(&0xFF00_FF00), "hud overlay");
    }

    /// The HUD draws *after* the world, so it wins where they overlap.
    #[test]
    fn the_hud_draws_over_the_world() {
        let mut surfaces = surfaces();
        render_frame(
            &mut surfaces,
            &world(WorldMode::Playing, 0xFF00_0000),
            false,
            &[WorldDraw::untextured(&[triangle(0xFFFF_0000, 0.0)])],
            |graphics| {
                graphics.set_color(0x0000FF);
                graphics.fill_rect(0, 0, LOGICAL_WIDTH as i32, LOGICAL_HEIGHT as i32);
            },
        );
        assert!(
            !surfaces.color.pixels.contains(&0xFFFF_0000),
            "the full-screen HUD fill covered the geometry"
        );
    }

    /// A dialogue frame skips the world half but still draws the HUD.
    #[test]
    fn a_dialogue_frame_draws_only_the_hud() {
        let mut surfaces = surfaces();
        let outcome = render_frame_with_fault(
            &mut surfaces,
            WorldMode::Dialogue,
            &world(WorldMode::Dialogue, 0xFF10_2030),
            false,
            FrameFault::None,
            &[WorldDraw::untextured(&[triangle(0xFFFF_0000, 0.0)])],
            |graphics| {
                graphics.set_color(0x00FF00);
                graphics.fill_rect(0, 0, 4, 4);
            },
        );
        assert_eq!(
            outcome.steps,
            vec![FrameStep::GameStateUpdate, FrameStep::HudRender]
        );
        assert_eq!(outcome.triangles_drawn, 0, "no world geometry");
        assert!(outcome.world_steps.is_empty());
        assert!(
            surfaces.color.pixels.contains(&0xFF00_FF00),
            "hud still drew"
        );
    }

    /// A pending resume abandons the frame before anything is touched.
    #[test]
    fn a_pending_resume_leaves_the_surface_untouched() {
        let mut surfaces = surfaces();
        let before = surfaces.color.fnv1a64();
        let outcome = render_frame(
            &mut surfaces,
            &world(WorldMode::Playing, 0xFF10_2030),
            true,
            &[WorldDraw::untextured(&[triangle(0xFFFF_0000, 0.0)])],
            |graphics| {
                graphics.set_color(0x00FF00);
                graphics.fill_rect(0, 0, 8, 8);
            },
        );
        assert!(outcome.steps.is_empty());
        assert_eq!(outcome.digest, before, "nothing was drawn at all");
    }

    /// A frame that faults draws nothing -- not even the HUD.
    #[test]
    fn a_faulting_frame_draws_nothing_including_the_hud() {
        let mut surfaces = surfaces();
        let before = surfaces.color.fnv1a64();
        // The exception is evidence from the actual update, not something a
        // rendering layer may infer merely from the current mode.
        let outcome = render_frame_with_fault(
            &mut surfaces,
            WorldMode::LoadLocation,
            &world(WorldMode::LoadLocation, 0xFF10_2030),
            false,
            FrameFault::InUpdateWorld,
            &[WorldDraw::untextured(&[triangle(0xFFFF_0000, 0.0)])],
            |graphics| {
                graphics.set_color(0x00FF00);
                graphics.fill_rect(0, 0, 8, 8);
            },
        );
        assert!(!outcome.steps.contains(&FrameStep::HudRender));
        assert_eq!(outcome.digest, before, "the catch abandoned the frame");
    }

    /// Depth ordering survives the whole loop: a nearer triangle wins whichever
    /// order the two are submitted in.
    #[test]
    fn depth_ordering_holds_through_the_frame_loop() {
        let near = triangle(0xFF00_FF00, -0.5);
        let far = triangle(0xFF00_00FF, 0.5);

        for order in [[near, far], [far, near]] {
            let mut surfaces = surfaces();
            render_frame(
                &mut surfaces,
                &world(WorldMode::Playing, 0xFF00_0000),
                false,
                &[WorldDraw::untextured(&order)],
                |_| {},
            );
            assert!(surfaces.color.pixels.contains(&0xFF00_FF00), "near wins");
            assert!(
                !surfaces.color.pixels.contains(&0xFF00_00FF),
                "far never shows"
            );
        }
    }

    /// The same frame renders to the same digest -- the property a golden test
    /// needs.
    #[test]
    fn a_frame_is_reproducible() {
        let render = || {
            let mut surfaces = surfaces();
            render_frame(
                &mut surfaces,
                &world(WorldMode::Playing, 0xFF12_3456),
                false,
                &[WorldDraw::untextured(&[triangle(0xFFAB_CDEF, 0.0)])],
                |graphics| {
                    graphics.set_color(0x654321);
                    graphics.fill_rect(2, 3, 20, 10);
                },
            )
            .digest
        };
        assert_eq!(render(), render());
    }

    /// Every world mode drives the loop without panicking, and only the four
    /// that draw the world produce geometry.
    #[test]
    fn every_mode_drives_the_loop_safely() {
        let drawing = [
            WorldMode::Playing,
            WorldMode::SublevelConnection,
            WorldMode::Death,
            WorldMode::Ending,
        ];
        for mode in [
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
        ] {
            let mut surfaces = surfaces();
            let outcome = render_frame(
                &mut surfaces,
                &world(mode, 0xFF00_0000),
                false,
                &[WorldDraw::untextured(&[triangle(0xFFFF_0000, 0.0)])],
                |_| {},
            );
            assert_eq!(
                outcome.triangles_drawn > 0,
                drawing.contains(&mode),
                "{mode:?}"
            );
        }
    }
}
