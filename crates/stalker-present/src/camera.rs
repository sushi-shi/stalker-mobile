//! The interactive orbit/fly inspection camera shared by the museum viewer and
//! the native desktop host.
//!
//! Extracted from `stalker-web` so both frontends frame a recovered room with
//! **one** controller: the same default orbit pose, the same fly-mode basis,
//! the same clip planes, and the same conversion to the engine's canonical
//! [`InspectionCamera`]. `stalker-web` is `#![cfg(target_arch = "wasm32")]`,
//! so none of this behavior was natively testable while it lived there.

use glam::{Mat4, Vec3};
use stalker_engine::InspectionCamera;
use stalker_scene::{Bounds, LevelRuntimeProfile, ScreenAxes, UpAxis, MASCOT_LEVEL_WORLD_TO_MODEL};

/// Held-key fly speed, in multiples of the framed bounds radius per second.
pub const FLY_KEYBOARD_RADII_PER_SECOND: f32 = 1.5;
/// Held-pointer fly speed. Intentionally slower than W/S so a held mouse
/// button is useful for inspecting a model rather than flying through it.
pub const FLY_POINTER_RADII_PER_SECOND: f32 = 0.4;
/// Deterministic step for a click that begins and ends between frames.
pub const FLY_POINTER_CLICK_RADII: f32 = 0.015;

/// Fixed scale for level flight in source level-coordinate units. With the
/// keyboard multiplier this is 90 units per second (360 with Shift),
/// independent of map or room bounds. Mascot scenes apply their recovered
/// world-to-model factor at the final conversion, so a Sony Ericsson level
/// does not move forty times faster than the equivalent Nokia map.
/// Standalone model exhibits retain framing-radius scaling.
pub const LEVEL_FLY_SPEED_SCALE: f32 = 60.0;

/// Fly-mode pointer look sensitivity, in radians per pixel of pointer motion.
pub const FLY_LOOK_RADIANS_PER_PIXEL: f32 = 0.003;
/// Orbit-mode drag sensitivity, in radians per pixel of pointer motion.
pub const ORBIT_DRAG_RADIANS_PER_PIXEL: f32 = 0.008;
/// Pitch clamp shared by every host, just shy of straight up or down so the
/// look-at basis never degenerates against the up axis.
pub const PITCH_LIMIT_RADIANS: f32 = 1.52;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraMode {
    Orbit,
    Fly,
}

/// Pointer-button locomotion sign: bit 0 (primary) flies forward, bit 1
/// (secondary) flies backward, both together cancel.
pub fn fly_pointer_direction(buttons: u16) -> f32 {
    f32::from(u8::from(buttons & 1 != 0)) - f32::from(u8::from(buttons & 2 != 0))
}

/// Scale used by fly locomotion. Levels share one source-coordinate speed,
/// converted to the selected runtime's SceneV1 basis; only a standalone model
/// follows its framing radius.
pub fn fly_speed_scale(level_up_axis: Option<UpAxis>, framing_radius: f32) -> f32 {
    match level_up_axis {
        Some(UpAxis::Y) => LEVEL_FLY_SPEED_SCALE,
        Some(UpAxis::Z) => LEVEL_FLY_SPEED_SCALE * MASCOT_LEVEL_WORLD_TO_MODEL,
        None => framing_radius.max(0.0001),
    }
}

/// The scene's vertical axis as a world vector.
pub fn up_axis_vector(up_axis: UpAxis) -> Vec3 {
    match up_axis {
        UpAxis::Y => Vec3::Y,
        UpAxis::Z => Vec3::Z,
    }
}

/// The vertical axis a level runtime profile assembles its scenes in.
pub fn profile_up_axis(profile: LevelRuntimeProfile) -> Vec3 {
    match profile {
        LevelRuntimeProfile::M3g => Vec3::Y,
        LevelRuntimeProfile::Mascot => Vec3::Z,
    }
}

fn level_profile_point(point: Vec3, from: LevelRuntimeProfile, to: LevelRuntimeProfile) -> Vec3 {
    if from == to {
        return point;
    }
    match (from, to) {
        (LevelRuntimeProfile::M3g, LevelRuntimeProfile::Mascot) => {
            Vec3::new(point.x, -point.z, point.y) * MASCOT_LEVEL_WORLD_TO_MODEL
        }
        (LevelRuntimeProfile::Mascot, LevelRuntimeProfile::M3g) => {
            Vec3::new(point.x, point.z, -point.y) / MASCOT_LEVEL_WORLD_TO_MODEL
        }
        _ => point,
    }
}

pub struct Camera {
    pub mode: CameraMode,
    pub target: Vec3,
    pub position: Vec3,
    pub up: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub radius: f32,
    /// Whether the host currently holds the pointer: Pointer Lock on the
    /// canvas in the browser, a native cursor grab on the desktop.
    ///
    /// Fly *intent* and pointer *capture* are deliberately separate. Hosts
    /// used to treat `mode == Fly` as "the pointer is ours", which produced
    /// two defects at once. Look followed a pointer that was merely hovering
    /// the canvas, because a level opens in fly before anything is clicked.
    /// And releasing the pointer -- which Esc does unconditionally, by
    /// browser policy -- dropped the visitor out of fly, while the click that
    /// would re-acquire the pointer was itself gated on still *being* in fly,
    /// so flight could never be resumed. Leaving fly is a toolbar decision;
    /// losing the pointer only suspends input.
    pub pointer_captured: bool,
    /// Vertical field of view in degrees. Every inspection and museum view
    /// keeps the recovered 50; live play narrows it to 30 while the
    /// Enfield's telescopic sight is active (`GameState.setPerspective`).
    pub vertical_fov_degrees: f32,
}

impl Camera {
    pub fn new(bounds: Bounds, up: Vec3) -> Self {
        let target = Vec3::from_array(bounds.center);
        let radius = bounds.radius.max(0.0001);
        let mut camera = Self {
            mode: CameraMode::Orbit,
            target,
            position: Vec3::ZERO,
            up,
            yaw: 0.75,
            pitch: 0.35,
            distance: radius * 2.7,
            radius,
            pointer_captured: false,
            vertical_fov_degrees: 50.0,
        };
        camera.update_orbit_position();
        camera
    }

    /// The horizontal axis the yaw sweep is measured from, paired with `X`.
    fn horizontal_forward(&self) -> Vec3 {
        if self.up.z > 0.5 {
            Vec3::Y
        } else {
            Vec3::Z
        }
    }

    /// `+1` when a rising yaw turns the view toward the camera's right, `-1`
    /// when it turns left.
    ///
    /// The yaw sweep is built from `X` and [`Self::horizontal_forward`], and
    /// those two bases have *opposite* orientation about their own up axis:
    /// `X x Z = -Y` for a Y-up scene but `X x Y = +Z` for a Z-up one. So a
    /// rising yaw turns left in Y-up M3G scenes and right in Z-up Mascot
    /// scenes. Hard-coding either sign is therefore correct on one axis and
    /// inverted on the other, which is how the shipped code ended up with
    /// orbit subtracting and fly adding: each had been tuned against a
    /// different kind of scene. Deriving it keeps every pose bit-identical
    /// (this is only consulted when a delta is applied) while making the
    /// direction correct everywhere.
    fn yaw_sign_toward_right(&self) -> f32 {
        let orientation = Vec3::X.cross(self.horizontal_forward()).dot(self.up);
        if orientation < 0.0 {
            -1.0
        } else {
            1.0
        }
    }

    pub fn update_orbit_position(&mut self) {
        let horizontal = self.distance * self.pitch.cos();
        let horizontal_forward = self.horizontal_forward();
        self.position = self.target
            + Vec3::X * (horizontal * self.yaw.sin())
            + self.up * (self.distance * self.pitch.sin())
            + horizontal_forward * (horizontal * self.yaw.cos());
    }

    /// Applies an explicit orbit presentation while preserving the framed
    /// target and distance. Museum profile views use this for a broadside
    /// weapon opening; subsequent orbit input remains completely normal.
    pub fn set_orbit_angles(&mut self, yaw: f32, pitch: f32) {
        self.yaw = yaw;
        self.pitch = pitch.clamp(-PITCH_LIMIT_RADIANS, PITCH_LIMIT_RADIANS);
        if self.mode == CameraMode::Orbit {
            self.update_orbit_position();
        }
    }

    /// Re-expresses one physical level viewpoint in the other recovered
    /// runtime basis. Both map variants can therefore remain resident while a
    /// renderer switch preserves what the visitor was looking at.
    pub fn rebase_level_profile(&mut self, from: LevelRuntimeProfile, to: LevelRuntimeProfile) {
        if from == to {
            return;
        }
        self.target = level_profile_point(self.target, from, to);
        self.position = level_profile_point(self.position, from, to);
        self.yaw = std::f32::consts::PI - self.yaw;
        let scale = match (from, to) {
            (LevelRuntimeProfile::M3g, LevelRuntimeProfile::Mascot) => MASCOT_LEVEL_WORLD_TO_MODEL,
            (LevelRuntimeProfile::Mascot, LevelRuntimeProfile::M3g) => {
                1.0 / MASCOT_LEVEL_WORLD_TO_MODEL
            }
            _ => 1.0,
        };
        self.distance *= scale;
        self.radius *= scale;
        self.up = profile_up_axis(to);
        if self.mode == CameraMode::Orbit {
            self.update_orbit_position();
        }
    }

    /// Rotate the view by a pointer delta measured in pixels, with the single
    /// sign convention every host shares.
    ///
    /// A positive `dx` (pointer moving right) turns the view right and a
    /// positive `dy` (pointer moving down) looks down -- the non-inverted
    /// first-person convention, which the recovered game aim in `play.rs`
    /// also follows. The yaw sign needed to achieve that depends on the
    /// scene's up axis, so it comes from [`Self::yaw_sign_toward_right`]
    /// rather than a literal.
    ///
    /// This rule existed twice per host, once for orbit and once for fly, and
    /// the two copies disagreed: orbit subtracted `dx` while fly added it. So
    /// the fly camera yawed backwards in Y-up M3G scenes -- the reported
    /// defect -- while the orbit camera yawed backwards in Z-up Mascot ones.
    /// Neither host could catch it: `stalker-web` is wasm-only and the desktop
    /// handlers sit inside a winit event match. Keeping the rule here, once,
    /// makes it natively testable on both axes.
    pub fn apply_look_delta(&mut self, dx: f32, dy: f32, radians_per_pixel: f32) {
        self.yaw += dx * radians_per_pixel * self.yaw_sign_toward_right();
        self.pitch =
            (self.pitch + dy * radians_per_pixel).clamp(-PITCH_LIMIT_RADIANS, PITCH_LIMIT_RADIANS);
    }

    /// Orbit drag: turn the view by a pointer delta and re-derive the orbit
    /// position around the unchanged target.
    pub fn orbit_drag(&mut self, dx: f32, dy: f32) {
        self.apply_look_delta(dx, dy, ORBIT_DRAG_RADIANS_PER_PIXEL);
        self.update_orbit_position();
    }

    /// Whether fly look and locomotion may consume input right now: the
    /// visitor asked to fly *and* the host holds the pointer.
    pub fn fly_input_active(&self) -> bool {
        self.mode == CameraMode::Fly && self.pointer_captured
    }

    /// Records whether the host holds the pointer.
    ///
    /// Losing the pointer suspends look and locomotion; it never changes
    /// [`Camera::mode`], so the next click can re-acquire it and resume the
    /// same flight.
    pub fn set_pointer_captured(&mut self, captured: bool) {
        self.pointer_captured = captured;
    }

    /// Fly look: turn the view in place, leaving the position alone.
    ///
    /// Ignored unless [`Camera::fly_input_active`]. The guard lives here, in
    /// the one place both hosts route through, because the museum host cannot
    /// be tested natively and had exactly this check missing: with a level
    /// opening in fly, an unlocked pointer crossing the canvas turned the
    /// view before the visitor had clicked anything.
    pub fn fly_look(&mut self, dx: f32, dy: f32) {
        if !self.fly_input_active() {
            return;
        }
        self.apply_look_delta(dx, dy, FLY_LOOK_RADIANS_PER_PIXEL);
    }

    pub fn forward(&self) -> Vec3 {
        let horizontal_forward = self.horizontal_forward();
        (-Vec3::X * (self.yaw.sin() * self.pitch.cos())
            - self.up * self.pitch.sin()
            - horizontal_forward * (self.yaw.cos() * self.pitch.cos()))
        .normalize_or_zero()
    }

    pub fn view_direction(&self) -> Vec3 {
        if self.mode == CameraMode::Orbit {
            (self.target - self.position).normalize_or_zero()
        } else {
            self.forward()
        }
    }

    /// World-space axes of the screen plane. JSR-184 scaled Sprite3D nodes
    /// project their local unit X/Y rectangle onto these axes.
    pub fn screen_axes(&self) -> ScreenAxes {
        ScreenAxes::from_view(self.view_direction(), self.up)
    }

    pub fn matrix(&self, aspect: f32) -> Mat4 {
        self.scoped_matrix(aspect, None)
    }

    /// The projection-view matrix with an optional whole-level far plane.
    ///
    /// Whole-level scope must keep distant rooms inside the frustum while
    /// preserving the active room's near plane, so only the far plane is
    /// widened -- through the same shared clip contract, never a constant.
    /// `None` is the ordinary single-room matrix.
    pub fn scoped_matrix(&self, aspect: f32, far_radius: Option<f32>) -> Mat4 {
        // A fixed 0.01 near plane paired with a far plane hundreds of model
        // radii away exhausted Depth24 precision for Mascot's integer-scale
        // coordinates. Keep the inspection volume proportional to the asset
        // so adjacent front/back surfaces remain stably ordered.
        let distance = self.position.distance(self.target);
        let [near, far] = stalker_scene::inspection_clip_planes(self.radius, distance);
        let far = far_radius.map_or(far, |far_radius| {
            far.max(stalker_scene::inspection_clip_planes(far_radius, distance)[1])
        });
        let projection = Mat4::perspective_rh(
            self.vertical_fov_degrees.to_radians(),
            aspect.max(0.01),
            near,
            far,
        );
        let target = if self.mode == CameraMode::Orbit {
            self.target
        } else {
            self.position + self.forward()
        };
        projection * Mat4::look_at_rh(self.position, target, self.up)
    }

    pub fn reset(&mut self, bounds: Bounds) {
        *self = Self::new(bounds, self.up);
    }

    /// Frames one assembled level from the same physical side in either
    /// recovered runtime basis.
    ///
    /// Mascot maps M3G `(x, y, z)` into `(x, -z, y)`. The corresponding yaw
    /// is `PI - yaw`; applying the generic numeric yaw to both bases is a
    /// rotation, not a re-expression of the same view.
    pub fn reset_level(&mut self, bounds: Bounds, profile: LevelRuntimeProfile) {
        *self = Self::new(bounds, profile_up_axis(profile));
        if profile == LevelRuntimeProfile::Mascot {
            self.yaw = std::f32::consts::PI - self.yaw;
            self.update_orbit_position();
        }
    }

    /// Leaves fly *by the visitor's decision* -- the toolbar button, or the
    /// desktop's mode key. The host releases the pointer with it, so the
    /// capture flag drops too.
    pub fn leave_fly(&mut self) {
        self.pointer_captured = false;
        if self.mode == CameraMode::Fly {
            self.mode = CameraMode::Orbit;
            self.target = self.position + self.forward() * self.distance;
            self.update_orbit_position();
        }
    }

    pub fn apply_inspection_pose(&mut self, bounds: Bounds, pose: InspectionCamera) {
        self.radius = bounds.radius.max(0.0001);
        self.yaw = pose.yaw_degrees.to_radians();
        self.pitch = pose.pitch_degrees.to_radians();
        self.distance = self.radius.max(1.0);
        self.position = Vec3::from_array(pose.position);
        self.target = self.position + self.forward() * self.distance;
    }

    pub fn inspection_pose(&self) -> InspectionCamera {
        InspectionCamera {
            position: self.position.to_array(),
            yaw_degrees: self.yaw.to_degrees(),
            pitch_degrees: self.pitch.to_degrees(),
            free_flight: self.mode == CameraMode::Fly,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds() -> Bounds {
        Bounds {
            minimum: [-1.0; 3],
            maximum: [1.0; 3],
            center: [0.0; 3],
            radius: 2.0,
        }
    }

    /// The default framing is a shared visual contract: browser goldens and
    /// native captures both start from exactly this pose, so a change here
    /// moves every checked image at once and must be deliberate.
    #[test]
    fn the_default_orbit_pose_is_locked() {
        let camera = Camera::new(bounds(), Vec3::Y);
        assert_eq!(camera.yaw, 0.75);
        assert_eq!(camera.pitch, 0.35);
        assert_eq!(camera.distance, 5.4);
        let expected = Vec3::X * (5.4 * 0.35f32.cos() * 0.75f32.sin())
            + Vec3::Y * (5.4 * 0.35f32.sin())
            + Vec3::Z * (5.4 * 0.35f32.cos() * 0.75f32.cos());
        assert!((camera.position - expected).length() < 1e-5);
    }

    /// An orbit camera looks at its target; a fly camera looks along its own
    /// yaw/pitch basis. Leaving fly re-derives the orbit target ahead of the
    /// camera so the view does not jump.
    #[test]
    fn leaving_fly_keeps_the_view_direction() {
        let mut camera = Camera::new(bounds(), Vec3::Y);
        camera.mode = CameraMode::Fly;
        camera.position = Vec3::new(3.0, 1.0, -2.0);
        camera.yaw = 1.1;
        camera.pitch = -0.2;
        let before = camera.view_direction();
        camera.leave_fly();
        assert_eq!(camera.mode, CameraMode::Orbit);
        assert!((camera.view_direction() - before).length() < 1e-5);
    }

    /// The engine's canonical pose survives the round trip through the
    /// renderer camera, which is what keeps museum, editor, and native host
    /// agreeing about where the visitor stands.
    #[test]
    fn inspection_pose_round_trips() {
        let mut camera = Camera::new(bounds(), Vec3::Y);
        let pose = InspectionCamera {
            position: [5.0, 1.5, -4.0],
            yaw_degrees: 118.0,
            pitch_degrees: -12.0,
            free_flight: false,
        };
        camera.apply_inspection_pose(bounds(), pose);
        let restored = camera.inspection_pose();
        assert_eq!(restored.position, pose.position);
        assert!((restored.yaw_degrees - pose.yaw_degrees).abs() < 1e-3);
        assert!((restored.pitch_degrees - pose.pitch_degrees).abs() < 1e-3);
    }

    #[test]
    fn cross_runtime_rebase_preserves_the_physical_view() {
        let mut camera = Camera::new(bounds(), Vec3::Y);
        camera.mode = CameraMode::Fly;
        camera.position = Vec3::new(120.0, 18.0, -45.0);
        camera.target = Vec3::new(100.0, 12.0, -30.0);
        camera.yaw = 0.4;
        camera.pitch = -0.2;
        camera.distance = 32.0;
        camera.radius = 20.0;
        let original_position = camera.position;
        let original_target = camera.target;
        let original_yaw = camera.yaw;
        let original_distance = camera.distance;
        let original_radius = camera.radius;

        camera.rebase_level_profile(LevelRuntimeProfile::M3g, LevelRuntimeProfile::Mascot);
        assert_eq!(camera.up, Vec3::Z);
        assert!(
            (camera.position - Vec3::new(120.0, 45.0, 18.0) * MASCOT_LEVEL_WORLD_TO_MODEL).length()
                < 1e-5
        );
        assert!((camera.yaw - (std::f32::consts::PI - original_yaw)).abs() < 1e-5);

        camera.rebase_level_profile(LevelRuntimeProfile::Mascot, LevelRuntimeProfile::M3g);
        assert!((camera.position - original_position).length() < 1e-4);
        assert!((camera.target - original_target).length() < 1e-4);
        assert!((camera.yaw - original_yaw).abs() < 1e-5);
        assert!((camera.distance - original_distance).abs() < 1e-4);
        assert!((camera.radius - original_radius).abs() < 1e-4);
        assert_eq!(camera.up, Vec3::Y);
    }

    #[test]
    fn level_frame_is_the_same_physical_view_in_both_runtime_bases() {
        let m3g_bounds = Bounds {
            minimum: [8.0, 2.0, -7.0],
            maximum: [12.0, 6.0, -3.0],
            center: [10.0, 4.0, -5.0],
            radius: 3.0,
        };
        let transform = |point: [f32; 3]| {
            [point[0], -point[2], point[1]].map(|value| value * MASCOT_LEVEL_WORLD_TO_MODEL)
        };
        let mascot_bounds = Bounds {
            minimum: transform(m3g_bounds.minimum),
            maximum: transform(m3g_bounds.maximum),
            center: transform(m3g_bounds.center),
            radius: m3g_bounds.radius * MASCOT_LEVEL_WORLD_TO_MODEL,
        };

        let mut m3g = Camera::new(m3g_bounds, Vec3::Y);
        m3g.reset_level(m3g_bounds, LevelRuntimeProfile::M3g);
        let mut expected = Camera::new(m3g_bounds, Vec3::Y);
        expected.rebase_level_profile(LevelRuntimeProfile::M3g, LevelRuntimeProfile::Mascot);
        let mut mascot = Camera::new(mascot_bounds, Vec3::Z);
        mascot.reset_level(mascot_bounds, LevelRuntimeProfile::Mascot);

        assert!((mascot.target - expected.target).length() < 1e-6);
        assert!((mascot.position - expected.position).length() < 1e-6);
        assert!((mascot.yaw - expected.yaw).abs() < 1e-6);
        assert!((mascot.pitch - expected.pitch).abs() < 1e-6);
        assert!((mascot.distance - expected.distance).abs() < 1e-6);
        assert_eq!(mascot.up, Vec3::Z);
    }

    /// The whole-level far plane may only widen the frustum: the active
    /// room's near plane and every not-larger level radius leave the matrix
    /// bit-identical, so section scope and small levels keep their goldens.
    #[test]
    fn the_whole_level_far_plane_only_widens() {
        let camera = Camera::new(bounds(), Vec3::Y);
        assert_eq!(camera.scoped_matrix(1.5, None), camera.matrix(1.5));
        assert_eq!(
            camera.scoped_matrix(1.5, Some(camera.radius)),
            camera.matrix(1.5)
        );
        assert_ne!(
            camera.scoped_matrix(1.5, Some(camera.radius * 64.0)),
            camera.matrix(1.5)
        );
    }

    /// The other half of the composed-character orientation contract.
    ///
    /// `pers.m3g`'s rig is authored facing +Z -- pinned by
    /// `stalker_scene`'s `the_composed_m3g_character_rig_is_authored_facing
    /// _forward` -- and the runtime adds no rotation of its own beyond the
    /// recovered spawn yaw about +Y. So an exhibit that frames a Y-up M3G
    /// model from the shared default pose opens on its *front*, which is why
    /// M3G must never be given Mascot's 180-degree presentation rotation: it
    /// would turn every composed enemy's back to the visitor.
    #[test]
    fn the_default_camera_stands_in_front_of_a_y_up_rig() {
        let camera = Camera::new(bounds(), Vec3::Y);
        let offset = camera.position - Vec3::from_array(bounds().center);
        assert!(
            offset.z > 0.0,
            "the default camera must stand on the +Z side: {offset:?}"
        );
        // And it looks back along -Z at the model, rather than past it.
        assert!(camera.view_direction().z < 0.0);
    }

    /// The screen-space right vector of the current view, used to state
    /// "turned right" without depending on any yaw sign convention.
    fn camera_right(camera: &Camera) -> Vec3 {
        camera.view_direction().cross(camera.up).normalize()
    }

    /// The reported defect: in fly mode the camera yawed *opposite* to
    /// horizontal pointer movement. Stated without reference to the yaw sign
    /// -- after a rightward pointer delta the new facing must lean toward the
    /// old facing's right-hand side -- so it holds for Y-up and Z-up scenes
    /// alike and cannot be satisfied by flipping a constant somewhere else.
    #[test]
    fn pointer_right_turns_the_view_right_in_both_modes() {
        for up in [Vec3::Y, Vec3::Z] {
            for mode in [CameraMode::Orbit, CameraMode::Fly] {
                let mut camera = Camera::new(bounds(), up);
                camera.mode = mode;
                let before = camera.view_direction();
                let right = camera_right(&camera);
                let pitch = camera.pitch;
                camera.pointer_captured = true;
                match mode {
                    CameraMode::Orbit => camera.orbit_drag(40.0, 0.0),
                    CameraMode::Fly => camera.fly_look(40.0, 0.0),
                }
                let after = camera.view_direction();
                assert!(
                    after.dot(right) > 0.05,
                    "{mode:?} with up {up:?} did not turn right: {before:?} -> {after:?}"
                );
                assert_eq!(
                    camera.pitch, pitch,
                    "a horizontal delta must not change pitch"
                );
            }
        }
    }

    /// Pointer down looks down -- the non-inverted convention -- in both
    /// modes, and the pitch clamp keeps the look-at basis away from the pole.
    #[test]
    fn pointer_down_looks_down_and_pitch_stays_clamped() {
        for mode in [CameraMode::Orbit, CameraMode::Fly] {
            let mut camera = Camera::new(bounds(), Vec3::Y);
            camera.mode = mode;
            let before = camera.view_direction().dot(camera.up);
            camera.apply_look_delta(0.0, 30.0, FLY_LOOK_RADIANS_PER_PIXEL);
            if mode == CameraMode::Orbit {
                camera.update_orbit_position();
            }
            assert!(
                camera.view_direction().dot(camera.up) < before,
                "{mode:?} did not look down"
            );
        }
        let mut camera = Camera::new(bounds(), Vec3::Y);
        camera.apply_look_delta(0.0, 1.0e6, FLY_LOOK_RADIANS_PER_PIXEL);
        assert_eq!(camera.pitch, PITCH_LIMIT_RADIANS);
        camera.apply_look_delta(0.0, -1.0e6, FLY_LOOK_RADIANS_PER_PIXEL);
        assert_eq!(camera.pitch, -PITCH_LIMIT_RADIANS);
    }

    /// Orbit and fly differ only in sensitivity, never in direction. The two
    /// used to disagree in sign, which is exactly the bug users hit.
    #[test]
    fn orbit_and_fly_look_in_the_same_direction() {
        let mut orbit = Camera::new(bounds(), Vec3::Y);
        let mut fly = Camera::new(bounds(), Vec3::Y);
        orbit.apply_look_delta(10.0, 7.0, ORBIT_DRAG_RADIANS_PER_PIXEL);
        fly.apply_look_delta(10.0, 7.0, FLY_LOOK_RADIANS_PER_PIXEL);
        let orbit_yaw = orbit.yaw - 0.75;
        let fly_yaw = fly.yaw - 0.75;
        assert!(orbit_yaw < 0.0 && fly_yaw < 0.0, "{orbit_yaw} {fly_yaw}");
        assert!((orbit.pitch - 0.35) > 0.0 && (fly.pitch - 0.35) > 0.0);
        // Identical up to the two sensitivities, so no host can drift.
        let ratio = ORBIT_DRAG_RADIANS_PER_PIXEL / FLY_LOOK_RADIANS_PER_PIXEL;
        assert!((orbit_yaw - fly_yaw * ratio).abs() < 1e-6);
    }

    /// The orbit drag path is unchanged by the consolidation: it must still be
    /// exactly the historical `yaw -= dx * 0.008` / `pitch += dy * 0.008`
    /// followed by an orbit position update, or every browser golden that
    /// drags the inspection camera would move.
    #[test]
    fn orbit_drag_matches_the_historical_expression() {
        let mut consolidated = Camera::new(bounds(), Vec3::Y);
        let mut historical = Camera::new(bounds(), Vec3::Y);
        for (dx, dy) in [(12.0, -5.0), (-3.0, 40.0), (0.0, 0.0), (250.0, 250.0)] {
            consolidated.orbit_drag(dx, dy);
            historical.yaw -= dx * 0.008;
            historical.pitch = (historical.pitch + dy * 0.008).clamp(-1.52, 1.52);
            historical.update_orbit_position();
            assert_eq!(consolidated.yaw, historical.yaw);
            assert_eq!(consolidated.pitch, historical.pitch);
            assert_eq!(consolidated.position, historical.position);
        }
    }

    /// The reported defect: a level opens in fly, so a pointer merely
    /// crossing the canvas -- no click, no lock -- turned the view. Fly
    /// *intent* alone must never be enough to consume look input.
    #[test]
    fn an_uncaptured_pointer_never_turns_the_fly_camera() {
        for up in [Vec3::Y, Vec3::Z] {
            let mut camera = Camera::new(bounds(), up);
            camera.mode = CameraMode::Fly;
            assert!(!camera.pointer_captured, "a new camera holds no pointer");
            assert!(!camera.fly_input_active());
            let before = (camera.yaw, camera.pitch, camera.position);
            camera.fly_look(120.0, -80.0);
            assert_eq!((camera.yaw, camera.pitch, camera.position), before);
            // The very same delta *is* consumed once the host holds it.
            camera.set_pointer_captured(true);
            assert!(camera.fly_input_active());
            camera.fly_look(120.0, -80.0);
            assert_ne!((camera.yaw, camera.pitch), (before.0, before.1));
        }
    }

    /// Esc releases the browser's pointer lock whatever the page wants, so
    /// losing the pointer must not be read as "stop flying": the mode stays
    /// Fly, input stays suspended until the pointer is re-acquired, and the
    /// visitor's position and facing are untouched by the release.
    #[test]
    fn releasing_the_pointer_suspends_input_without_leaving_fly() {
        let mut camera = Camera::new(bounds(), Vec3::Y);
        camera.mode = CameraMode::Fly;
        camera.set_pointer_captured(true);
        camera.fly_look(30.0, 10.0);
        let flown = (camera.yaw, camera.pitch, camera.position, camera.mode);

        camera.set_pointer_captured(false);
        assert_eq!(camera.mode, CameraMode::Fly, "Esc must not leave fly");
        assert!(!camera.fly_input_active());
        camera.fly_look(200.0, 200.0);
        assert_eq!(
            (camera.yaw, camera.pitch, camera.position, camera.mode),
            flown,
            "a released pointer must not move or turn the camera"
        );

        // A later click re-acquires it and flight resumes from where it was.
        camera.set_pointer_captured(true);
        assert!(camera.fly_input_active());
        camera.fly_look(30.0, 0.0);
        assert_ne!(camera.yaw, flown.0);
    }

    /// Leaving fly is the *visitor's* decision, and the host releases the
    /// pointer with it, so the capture flag must not survive as a stale
    /// "still ours" claim.
    #[test]
    fn leaving_fly_releases_the_pointer() {
        let mut camera = Camera::new(bounds(), Vec3::Y);
        camera.mode = CameraMode::Fly;
        camera.set_pointer_captured(true);
        camera.leave_fly();
        assert_eq!(camera.mode, CameraMode::Orbit);
        assert!(!camera.pointer_captured);
        assert!(!camera.fly_input_active());
    }

    #[test]
    fn fly_pointer_buttons_move_in_opposite_directions_and_cancel_together() {
        assert_eq!(fly_pointer_direction(0), 0.0);
        assert_eq!(fly_pointer_direction(1), 1.0);
        assert_eq!(fly_pointer_direction(2), -1.0);
        assert_eq!(fly_pointer_direction(3), 0.0);
    }

    #[test]
    fn level_flight_is_constant_and_standalone_flight_remains_size_scaled() {
        assert_eq!(fly_speed_scale(Some(UpAxis::Y), 2.0), LEVEL_FLY_SPEED_SCALE);
        assert_eq!(
            fly_speed_scale(Some(UpAxis::Y), 40.0),
            LEVEL_FLY_SPEED_SCALE
        );
        assert_eq!(
            fly_speed_scale(Some(UpAxis::Z), 40.0),
            LEVEL_FLY_SPEED_SCALE * MASCOT_LEVEL_WORLD_TO_MODEL
        );
        assert_eq!(fly_speed_scale(None, 3.5), 3.5);
        assert_eq!(fly_speed_scale(None, 0.0), 0.0001);
    }

    /// A Z-up scene orbits around Z: the fallback horizontal axis switches so
    /// the default pose does not collapse onto the up axis.
    #[test]
    fn z_up_scenes_use_their_own_horizontal_basis() {
        let camera = Camera::new(bounds(), Vec3::Z);
        assert!(camera.position.z > 0.0);
        assert!(camera.screen_axes().right.dot(Vec3::Z).abs() < 1e-5);
    }
}
