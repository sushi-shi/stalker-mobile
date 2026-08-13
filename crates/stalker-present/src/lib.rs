//! Shared presentation state for the modern game, museum, and exhibit editor.
//!
//! This crate contains no window, DOM, or GPU-surface types. Frontends turn a
//! [`RenderSnapshot`] into platform events and `stalker-gpu` draw calls.

pub mod camera;
pub mod level;

pub use camera::{
    fly_pointer_direction, locality_fly_radius, profile_up_axis, up_axis_vector, Camera,
    CameraMode, FLY_KEYBOARD_RADII_PER_SECOND, FLY_POINTER_CLICK_RADII,
    FLY_POINTER_RADII_PER_SECOND,
};
pub use level::{
    level_inspection_runtime, level_inspection_sections, level_render_bundle, LevelBundleError,
    LevelRenderAsset, LevelRenderBundle,
};

use serde::{Deserialize, Serialize};
use stalker_content::{EntityId, LevelId, TextKey};
use stalker_engine::{GameSnapshot, InspectionCamera, InspectionSnapshot};

pub const FAITHFUL_LOGICAL_WIDTH: u32 = 176;
pub const FAITHFUL_LOGICAL_HEIGHT: u32 = 208;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogicalCanvas {
    pub width: u32,
    pub height: u32,
}

impl LogicalCanvas {
    pub const FAITHFUL_N70: Self = Self {
        width: FAITHFUL_LOGICAL_WIDTH,
        height: FAITHFUL_LOGICAL_HEIGHT,
    };

    /// Largest integer-scaled canvas centered inside a physical surface.
    pub fn fit_integer(self, physical_width: u32, physical_height: u32) -> CanvasPlacement {
        let scale = (physical_width / self.width)
            .min(physical_height / self.height)
            .max(1);
        let width = self.width.saturating_mul(scale);
        let height = self.height.saturating_mul(scale);
        CanvasPlacement {
            x: physical_width.saturating_sub(width) / 2,
            y: physical_height.saturating_sub(height) / 2,
            width,
            height,
            integer_scale: scale,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanvasPlacement {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub integer_scale: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CameraSnapshot {
    pub position: [f32; 3],
    pub yaw_degrees: f32,
    pub pitch_degrees: f32,
    pub vertical_fov_degrees: f32,
    pub free_flight: bool,
}

impl From<InspectionCamera> for CameraSnapshot {
    fn from(camera: InspectionCamera) -> Self {
        Self {
            position: camera.position,
            yaw_degrees: camera.yaw_degrees,
            pitch_degrees: camera.pitch_degrees,
            vertical_fov_degrees: 50.0,
            free_flight: camera.free_flight,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenderEntity {
    pub id: EntityId,
    pub position: [f32; 3],
    pub yaw_degrees: f32,
    pub visible: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextRun {
    pub key: TextKey,
    pub arguments: Vec<(String, String)>,
    pub position: [f32; 2],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenderSnapshot {
    pub logical_canvas: LogicalCanvas,
    pub camera: CameraSnapshot,
    pub clear_color: u32,
    pub level: Option<LevelId>,
    pub section_index: Option<usize>,
    pub animation_time_milliseconds: f32,
    pub entities: Vec<RenderEntity>,
    pub text: Vec<TextRun>,
}

#[derive(Debug, Default)]
pub struct Presentation;

impl Presentation {
    pub fn extract_game(snapshot: &GameSnapshot) -> RenderSnapshot {
        let player = snapshot
            .entities
            .iter()
            .find(|entity| entity.id.as_str() == "player");
        let camera = player.map_or(
            CameraSnapshot {
                position: [0.0; 3],
                yaw_degrees: 0.0,
                pitch_degrees: 0.0,
                vertical_fov_degrees: 50.0,
                free_flight: false,
            },
            |player| CameraSnapshot {
                position: player.transform.position,
                yaw_degrees: player.transform.yaw_degrees,
                pitch_degrees: player.transform.pitch_degrees,
                vertical_fov_degrees: 50.0,
                free_flight: false,
            },
        );
        RenderSnapshot {
            logical_canvas: LogicalCanvas::FAITHFUL_N70,
            camera,
            clear_color: 0xff00_0000,
            level: None,
            section_index: None,
            animation_time_milliseconds: snapshot.now_milliseconds as f32,
            entities: snapshot
                .entities
                .iter()
                .map(|entity| RenderEntity {
                    id: entity.id.clone(),
                    position: entity.transform.position,
                    yaw_degrees: entity.transform.yaw_degrees,
                    visible: entity.health.is_none_or(|health| health.current > 0),
                })
                .collect(),
            text: snapshot
                .active_dialogue
                .as_ref()
                .map_or_else(Vec::new, |dialogue| {
                    let speeches =
                        dialogue
                            .speech
                            .iter()
                            .enumerate()
                            .map(|(index, speech)| TextRun {
                                key: speech.text.clone(),
                                arguments: Vec::new(),
                                position: [8.0, 132.0 + index as f32 * 12.0],
                            });
                    let choices =
                        dialogue
                            .choices
                            .iter()
                            .enumerate()
                            .map(|(index, choice)| TextRun {
                                key: choice.text.clone(),
                                arguments: Vec::new(),
                                position: [12.0, 168.0 + index as f32 * 12.0],
                            });
                    speeches.chain(choices).collect()
                }),
        }
    }

    pub fn extract_inspection(snapshot: &InspectionSnapshot) -> RenderSnapshot {
        RenderSnapshot {
            logical_canvas: LogicalCanvas::FAITHFUL_N70,
            camera: snapshot.camera.into(),
            clear_color: snapshot.background_color,
            level: Some(snapshot.level.clone()),
            section_index: Some(snapshot.section_index),
            animation_time_milliseconds: snapshot.animation_time_milliseconds,
            entities: Vec::new(),
            text: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FreeCamera {
    pub pose: CameraSnapshot,
    pub movement_speed: f32,
    pub look_sensitivity: f32,
}

impl FreeCamera {
    pub fn from_snapshot(snapshot: CameraSnapshot, scene_radius: f32) -> Self {
        Self {
            pose: CameraSnapshot {
                free_flight: true,
                ..snapshot
            },
            movement_speed: scene_radius.max(0.0001) * 0.4,
            look_sensitivity: 0.1,
        }
    }

    pub fn look(&mut self, horizontal: f32, vertical: f32) {
        self.pose.yaw_degrees += horizontal * self.look_sensitivity;
        self.pose.pitch_degrees =
            (self.pose.pitch_degrees - vertical * self.look_sensitivity).clamp(-89.0, 89.0);
    }

    pub fn move_local(&mut self, right: f32, up: f32, forward: f32, seconds: f32) {
        let yaw = self.pose.yaw_degrees.to_radians();
        let forward_axis = [yaw.sin(), 0.0, -yaw.cos()];
        let right_axis = [yaw.cos(), 0.0, yaw.sin()];
        let distance = self.movement_speed * seconds.max(0.0);
        for axis in 0..3 {
            self.pose.position[axis] += (right_axis[axis] * right
                + forward_axis[axis] * forward
                + if axis == 1 { up } else { 0.0 })
                * distance;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faithful_canvas_uses_centered_integer_scaling() {
        let placement = LogicalCanvas::FAITHFUL_N70.fit_integer(1280, 800);
        assert_eq!(placement.integer_scale, 3);
        assert_eq!([placement.width, placement.height], [528, 624]);
        assert_eq!([placement.x, placement.y], [376, 88]);
    }

    #[test]
    fn free_camera_is_unrestricted_but_pitch_is_bounded() {
        let mut camera = FreeCamera::from_snapshot(
            CameraSnapshot {
                position: [0.0; 3],
                yaw_degrees: 0.0,
                pitch_degrees: 0.0,
                vertical_fov_degrees: 50.0,
                free_flight: true,
            },
            10.0,
        );
        camera.look(100.0, -2_000.0);
        camera.move_local(0.0, 1.0, 1.0, 1.0);
        assert_eq!(camera.pose.pitch_degrees, 89.0);
        assert!(camera.pose.position[1] > 0.0);
        assert_ne!(camera.pose.position[2], 0.0);
    }
}
