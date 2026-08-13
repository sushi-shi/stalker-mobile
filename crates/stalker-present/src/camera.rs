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
use stalker_scene::{Bounds, LevelRuntimeProfile, ScreenAxes, UpAxis};

/// Held-key fly speed, in multiples of the framed bounds radius per second.
pub const FLY_KEYBOARD_RADII_PER_SECOND: f32 = 1.5;
/// Held-pointer fly speed. Intentionally slower than W/S so a held mouse
/// button is useful for inspecting a model rather than flying through it.
pub const FLY_POINTER_RADII_PER_SECOND: f32 = 0.4;
/// Deterministic step for a click that begins and ends between frames.
pub const FLY_POINTER_CLICK_RADII: f32 = 0.015;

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

/// Smooth locality-based fly-speed radius for multi-room flight.
///
/// The historical rule scaled fly speed by the *active* section's bounds
/// radius, which snapped abruptly when navigation switched rooms and never
/// updated at all while flying across room or map boundaries in a whole-level
/// or whole-exhibit view. This replaces it with a blend over every resident
/// room sphere `(center, radius)`: each room votes for its own radius with the
/// weight `(r / (d + r))^2`, where `d` is the camera's distance to the room
/// center. The weight is `1` at a room's center, `1/4` at its boundary, and
/// falls off with the inverse square of distance beyond it, so
///
/// - the result is continuous in `position` -- crossing a room or map
///   boundary can never snap the speed;
/// - near a room's center that room's own scale dominates;
/// - far from everything the blend stays bounded between the smallest and
///   largest room radius.
///
/// Rooms with a non-finite or non-positive radius are skipped; with no usable
/// rooms the caller's `fallback` (historically the camera's framing radius)
/// is returned unchanged, so standalone model viewers keep their behavior.
pub fn locality_fly_radius(rooms: &[(Vec3, f32)], position: Vec3, fallback: f32) -> f32 {
    let mut weighted = 0.0f32;
    let mut total = 0.0f32;
    for (center, radius) in rooms {
        if !radius.is_finite() || *radius <= 0.0 || !center.is_finite() {
            continue;
        }
        let distance = position.distance(*center);
        if !distance.is_finite() {
            continue;
        }
        let weight = (radius / (distance + radius)).powi(2);
        weighted += weight * radius;
        total += weight;
    }
    if total > 0.0 {
        weighted / total
    } else {
        fallback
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

pub struct Camera {
    pub mode: CameraMode,
    pub target: Vec3,
    pub position: Vec3,
    pub up: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub radius: f32,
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
        };
        camera.update_orbit_position();
        camera
    }

    pub fn update_orbit_position(&mut self) {
        let horizontal = self.distance * self.pitch.cos();
        let horizontal_forward = if self.up.z > 0.5 { Vec3::Y } else { Vec3::Z };
        self.position = self.target
            + Vec3::X * (horizontal * self.yaw.sin())
            + self.up * (self.distance * self.pitch.sin())
            + horizontal_forward * (horizontal * self.yaw.cos());
    }

    pub fn forward(&self) -> Vec3 {
        let horizontal_forward = if self.up.z > 0.5 { Vec3::Y } else { Vec3::Z };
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
        let projection = Mat4::perspective_rh(50.0f32.to_radians(), aspect.max(0.01), near, far);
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

    pub fn leave_fly(&mut self) {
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

    #[test]
    fn fly_pointer_buttons_move_in_opposite_directions_and_cancel_together() {
        assert_eq!(fly_pointer_direction(0), 0.0);
        assert_eq!(fly_pointer_direction(1), 1.0);
        assert_eq!(fly_pointer_direction(2), -1.0);
        assert_eq!(fly_pointer_direction(3), 0.0);
    }

    /// The locality fly radius is continuous across room boundaries -- no
    /// speed snap when flying from one room (or map) into another -- and it
    /// approaches each room's own scale near that room's center.
    #[test]
    fn locality_fly_radius_is_smooth_and_locally_dominated() {
        let rooms = [
            (Vec3::new(0.0, 0.0, 0.0), 2.0),
            (Vec3::new(100.0, 0.0, 0.0), 40.0),
        ];
        // Near each center, that room's radius dominates the blend.
        let near_small = locality_fly_radius(&rooms, Vec3::new(0.1, 0.0, 0.0), 1.0);
        let near_large = locality_fly_radius(&rooms, Vec3::new(99.0, 0.0, 0.0), 1.0);
        assert!(near_small < 8.0, "small room dominates: {near_small}");
        assert!(near_large > 30.0, "large room dominates: {near_large}");
        // Continuity: walking the whole span in small steps never jumps.
        let mut previous = locality_fly_radius(&rooms, Vec3::ZERO, 1.0);
        for step in 1..=1_000 {
            let position = Vec3::new(step as f32 * 0.1, 0.0, 0.0);
            let current = locality_fly_radius(&rooms, position, 1.0);
            assert!(
                (current - previous).abs() < 0.5,
                "speed snapped at {position:?}: {previous} -> {current}"
            );
            assert!(current >= 2.0 - 1e-4 && current <= 40.0 + 1e-4);
            previous = current;
        }
    }

    /// Without usable rooms the caller's fallback radius (historically the
    /// camera's framing radius) is preserved, so standalone model viewers and
    /// degenerate partitions keep their existing fly speed.
    #[test]
    fn locality_fly_radius_falls_back_without_usable_rooms() {
        assert_eq!(locality_fly_radius(&[], Vec3::ZERO, 3.5), 3.5);
        let degenerate = [
            (Vec3::ZERO, 0.0),
            (Vec3::ZERO, -1.0),
            (Vec3::ZERO, f32::NAN),
            (Vec3::new(f32::INFINITY, 0.0, 0.0), 1.0),
        ];
        assert_eq!(locality_fly_radius(&degenerate, Vec3::ZERO, 3.5), 3.5);
        // A single valid room among degenerates wins.
        let mixed = [(Vec3::ZERO, 0.0), (Vec3::ZERO, 7.0)];
        assert_eq!(locality_fly_radius(&mixed, Vec3::ZERO, 3.5), 7.0);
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
