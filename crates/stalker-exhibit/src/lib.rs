//! Museum exhibit layout documents.
//!
//! Layouts reference immutable recovered rooms. They can arrange previews,
//! add museum-only portals, annotations, bookmarks, and guided routes, but
//! cannot change game geometry or gameplay records.

use serde::{Deserialize, Serialize};
use stalker_content::{ContentDatabase, ExhibitId, LevelId, TextKey};
use stalker_present::CameraSnapshot;
use std::{collections::BTreeSet, fmt};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct RoomRef {
    pub level: LevelId,
    pub section: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoardRoom {
    pub room: RoomRef,
    pub board_position: [f32; 2],
    pub presentation_order: usize,
    pub visible: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortalEndpoint {
    pub room: RoomRef,
    pub viewpoint: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExhibitPortal {
    pub id: String,
    pub from: PortalEndpoint,
    pub to: PortalEndpoint,
    pub label: Option<TextKey>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CameraBookmark {
    pub id: String,
    pub room: RoomRef,
    pub label: TextKey,
    pub camera: CameraSnapshot,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExhibitAnnotation {
    pub id: String,
    pub room: RoomRef,
    pub label: TextKey,
    pub world_anchor: Option<[f32; 3]>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuidedRoute {
    pub id: String,
    pub bookmarks: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExhibitLayoutV1 {
    pub id: ExhibitId,
    pub title: TextKey,
    pub entry: PortalEndpoint,
    pub rooms: Vec<BoardRoom>,
    pub portals: Vec<ExhibitPortal>,
    pub bookmarks: Vec<CameraBookmark>,
    pub routes: Vec<GuidedRoute>,
    pub annotations: Vec<ExhibitAnnotation>,
}

impl ExhibitLayoutV1 {
    pub fn from_json(bytes: &[u8]) -> Result<Self, ExhibitError> {
        serde_json::from_slice(bytes).map_err(|error| ExhibitError::Json(error.to_string()))
    }

    pub fn to_json_pretty(&self) -> Result<Vec<u8>, ExhibitError> {
        serde_json::to_vec_pretty(self).map_err(|error| ExhibitError::Json(error.to_string()))
    }

    pub fn validate(&self, content: &ContentDatabase) -> ExhibitValidation {
        let mut diagnostics = Vec::new();
        let mut rooms = BTreeSet::new();
        for board_room in &self.rooms {
            if !rooms.insert(board_room.room.clone()) {
                diagnostics.push(ExhibitDiagnostic::new(
                    "exhibit.duplicate-room",
                    format!("room {:?} appears more than once", board_room.room),
                ));
            }
            validate_room(content, &board_room.room, &mut diagnostics);
            if !board_room
                .board_position
                .iter()
                .all(|value| value.is_finite())
            {
                diagnostics.push(ExhibitDiagnostic::new(
                    "exhibit.board-position",
                    format!("room {:?} has a non-finite board position", board_room.room),
                ));
            }
        }
        validate_endpoint(content, &self.entry, &mut diagnostics);

        let mut portal_ids = BTreeSet::new();
        for portal in &self.portals {
            if !portable_id(&portal.id) || !portal_ids.insert(&portal.id) {
                diagnostics.push(ExhibitDiagnostic::new(
                    "exhibit.portal-id",
                    format!("portal ID {:?} is invalid or duplicated", portal.id),
                ));
            }
            validate_endpoint(content, &portal.from, &mut diagnostics);
            validate_endpoint(content, &portal.to, &mut diagnostics);
        }

        let mut bookmark_ids = BTreeSet::new();
        for bookmark in &self.bookmarks {
            if !portable_id(&bookmark.id) || !bookmark_ids.insert(&bookmark.id) {
                diagnostics.push(ExhibitDiagnostic::new(
                    "exhibit.bookmark-id",
                    format!("bookmark ID {:?} is invalid or duplicated", bookmark.id),
                ));
            }
            validate_room(content, &bookmark.room, &mut diagnostics);
            if !bookmark
                .camera
                .position
                .iter()
                .all(|value| value.is_finite())
                || !bookmark.camera.yaw_degrees.is_finite()
                || !bookmark.camera.pitch_degrees.is_finite()
            {
                diagnostics.push(ExhibitDiagnostic::new(
                    "exhibit.camera",
                    format!("bookmark {} has a non-finite camera", bookmark.id),
                ));
            }
        }

        let mut annotation_ids = BTreeSet::new();
        for annotation in &self.annotations {
            if !portable_id(&annotation.id) || !annotation_ids.insert(&annotation.id) {
                diagnostics.push(ExhibitDiagnostic::new(
                    "exhibit.annotation-id",
                    format!("annotation ID {:?} is invalid or duplicated", annotation.id),
                ));
            }
            validate_room(content, &annotation.room, &mut diagnostics);
            if annotation
                .world_anchor
                .is_some_and(|anchor| !anchor.iter().all(|value| value.is_finite()))
            {
                diagnostics.push(ExhibitDiagnostic::new(
                    "exhibit.annotation-anchor",
                    format!("annotation {} has a non-finite anchor", annotation.id),
                ));
            }
        }

        let mut route_ids = BTreeSet::new();
        for route in &self.routes {
            if !portable_id(&route.id) || !route_ids.insert(&route.id) {
                diagnostics.push(ExhibitDiagnostic::new(
                    "exhibit.route-id",
                    format!("route ID {:?} is invalid or duplicated", route.id),
                ));
            }
            if route.bookmarks.is_empty() {
                diagnostics.push(ExhibitDiagnostic::new(
                    "exhibit.empty-route",
                    format!("route {} contains no bookmarks", route.id),
                ));
            }
            for bookmark in &route.bookmarks {
                if !bookmark_ids.contains(bookmark) {
                    diagnostics.push(ExhibitDiagnostic::new(
                        "exhibit.route-bookmark",
                        format!("route {} references absent bookmark {bookmark}", route.id),
                    ));
                }
            }
        }
        ExhibitValidation { diagnostics }
    }
}

fn validate_room(
    content: &ContentDatabase,
    room: &RoomRef,
    diagnostics: &mut Vec<ExhibitDiagnostic>,
) {
    match content.level(&room.level) {
        None => diagnostics.push(ExhibitDiagnostic::new(
            "exhibit.level",
            format!("level {} is absent", room.level),
        )),
        Some(level) if room.section >= level.map.sections.len() => {
            diagnostics.push(ExhibitDiagnostic::new(
                "exhibit.section",
                format!(
                    "level {} has no section {} (section count {})",
                    room.level,
                    room.section,
                    level.map.sections.len()
                ),
            ));
        }
        Some(_) => {}
    }
}

fn validate_endpoint(
    content: &ContentDatabase,
    endpoint: &PortalEndpoint,
    diagnostics: &mut Vec<ExhibitDiagnostic>,
) {
    validate_room(content, &endpoint.room, diagnostics);
    let Some(viewpoint) = endpoint.viewpoint else {
        return;
    };
    let Some(level) = content.level(&endpoint.room.level) else {
        return;
    };
    let Some(section) = level.map.sections.get(endpoint.room.section) else {
        return;
    };
    if viewpoint >= section.viewpoints.len() {
        diagnostics.push(ExhibitDiagnostic::new(
            "exhibit.viewpoint",
            format!(
                "level {} section {} has no viewpoint {}",
                endpoint.room.level, endpoint.room.section, viewpoint
            ),
        ));
    }
}

fn portable_id(value: &str) -> bool {
    let mut bytes = value.bytes();
    matches!(bytes.next(), Some(b'a'..=b'z'))
        && bytes.all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_'))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExhibitDiagnostic {
    pub code: String,
    pub message: String,
}

impl ExhibitDiagnostic {
    fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExhibitValidation {
    pub diagnostics: Vec<ExhibitDiagnostic>,
}

impl ExhibitValidation {
    pub fn is_valid(&self) -> bool {
        self.diagnostics.is_empty()
    }
}

#[derive(Debug, Clone)]
pub struct ExhibitHistory {
    past: Vec<ExhibitLayoutV1>,
    present: ExhibitLayoutV1,
    future: Vec<ExhibitLayoutV1>,
}

impl ExhibitHistory {
    pub fn new(layout: ExhibitLayoutV1) -> Self {
        Self {
            past: Vec::new(),
            present: layout,
            future: Vec::new(),
        }
    }

    pub fn current(&self) -> &ExhibitLayoutV1 {
        &self.present
    }

    pub fn edit(&mut self, operation: impl FnOnce(&mut ExhibitLayoutV1)) {
        let previous = self.present.clone();
        operation(&mut self.present);
        if self.present != previous {
            self.past.push(previous);
            self.future.clear();
        }
    }

    pub fn undo(&mut self) -> bool {
        let Some(previous) = self.past.pop() else {
            return false;
        };
        self.future
            .push(std::mem::replace(&mut self.present, previous));
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.future.pop() else {
            return false;
        };
        self.past.push(std::mem::replace(&mut self.present, next));
        true
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExhibitError {
    Json(String),
    InvalidNumber,
}

impl fmt::Display for ExhibitError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(message) => write!(formatter, "invalid exhibit JSON: {message}"),
            Self::InvalidNumber => formatter.write_str("exhibit coordinates must be finite"),
        }
    }
}

impl std::error::Error for ExhibitError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> ExhibitLayoutV1 {
        let room = RoomRef {
            level: LevelId::new("levels/l0").unwrap(),
            section: 0,
        };
        ExhibitLayoutV1 {
            id: ExhibitId::new("village").unwrap(),
            title: TextKey::new("exhibit-village").unwrap(),
            entry: PortalEndpoint {
                room: room.clone(),
                viewpoint: Some(0),
            },
            rooms: vec![BoardRoom {
                room: room.clone(),
                board_position: [10.0, 20.0],
                presentation_order: 0,
                visible: true,
            }],
            portals: Vec::new(),
            bookmarks: vec![CameraBookmark {
                id: "entrance".into(),
                room,
                label: TextKey::new("bookmark-entrance").unwrap(),
                camera: CameraSnapshot {
                    position: [1.0, 2.0, 3.0],
                    yaw_degrees: 90.0,
                    pitch_degrees: 0.0,
                    vertical_fov_degrees: 50.0,
                    free_flight: true,
                },
            }],
            routes: vec![GuidedRoute {
                id: "intro".into(),
                bookmarks: vec!["entrance".into()],
            }],
            annotations: Vec::new(),
        }
    }

    #[test]
    fn json_and_history_round_trip_without_touching_game_data() {
        let layout = sample();
        let bytes = layout.to_json_pretty().unwrap();
        assert_eq!(ExhibitLayoutV1::from_json(&bytes).unwrap(), layout);

        let mut history = ExhibitHistory::new(layout.clone());
        history.edit(|layout| layout.rooms[0].board_position[0] = 40.0);
        assert_eq!(history.current().rooms[0].board_position[0], 40.0);
        assert!(history.undo());
        assert_eq!(history.current(), &layout);
        assert!(history.redo());
        assert_eq!(history.current().rooms[0].board_position[0], 40.0);
    }
}
