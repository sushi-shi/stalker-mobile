//! Museum exhibit layout documents.
//!
//! Layouts reference immutable recovered rooms. They can arrange previews,
//! add museum-only portals, annotations, bookmarks, and guided routes, but
//! cannot change game geometry or gameplay records.

use serde::{Deserialize, Serialize};
use stalker_content::{ContentDatabase, ExhibitId, LevelId, TextKey};
use stalker_present::CameraSnapshot;
use stalker_scene::{level_runtime_position, LevelRuntimeProfile};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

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

/// Recovered facts about one level the board-to-world mapping needs: the
/// runtime profile (which fixes the ground plane) and each section's recovered
/// anchor in the level's own shared coordinates, plus the level's bounds
/// radius for the spacing fallback.
#[derive(Debug, Clone, PartialEq)]
pub struct ExhibitLevelAnchors {
    pub level: LevelId,
    pub profile: LevelRuntimeProfile,
    /// Section index -> recovered `LevelMapSection::anchor`, exactly as the
    /// level map stores it (the mapping applies the runtime basis itself).
    pub anchors: BTreeMap<usize, [f32; 3]>,
    /// The recovered level's bounds radius.
    pub radius: f32,
}

/// One placed level of a cross-map exhibit: the world-space root offset that
/// moves the level's whole recovered coordinate space onto the board's
/// arrangement.
#[derive(Debug, Clone, PartialEq)]
pub struct ExhibitLevelPlacement {
    pub level: LevelId,
    pub root_offset: [f32; 3],
}

/// The deterministic world placement derived from an exhibit board.
#[derive(Debug, Clone, PartialEq)]
pub struct ExhibitWorldLayout {
    /// World units per board unit -- the one spacing scale shared by every
    /// level, so inter-level distances follow the board proportionally.
    pub world_per_board_unit: f32,
    /// Every level the exhibit references, sorted by level ID.
    pub levels: Vec<ExhibitLevelPlacement>,
}

/// The half-span the exhibit editor seeds board positions into: it scales each
/// level's section anchors by `360 / level_radius`, so `radius / 360.0` is the
/// exact inverse when no level contributes a measurable board spread.
const EDITOR_BOARD_SEED_SPAN: f32 = 360.0;

/// The section anchor's ground-plane coordinates in the level's runtime basis.
///
/// The board is the reference level editor's strictly top-down arrangement, so
/// only the ground plane participates: for a Y-up (M3G) level that plane is
/// world X/Z, for a Z-up (Mascot) level it is world X/Y -- exactly the two
/// components the editor seeds board positions from (`anchor[0]`,
/// `anchor[2]`, which `level_runtime_position` maps onto the profile's ground
/// plane).
fn anchor_board_plane(anchor: [f32; 3], profile: LevelRuntimeProfile) -> [f32; 2] {
    let runtime = level_runtime_position(anchor, profile);
    match profile {
        LevelRuntimeProfile::M3g => [runtime[0], runtime[2]],
        LevelRuntimeProfile::Mascot => [runtime[0], runtime[1]],
    }
}

/// Lifts a ground-plane offset back into world space with a zero vertical
/// component: every level keeps its recovered height. The board authors a 2D
/// arrangement, so the vertical policy is deliberate and fixed here.
fn board_plane_offset(planar: [f32; 2], profile: LevelRuntimeProfile) -> [f32; 3] {
    match profile {
        LevelRuntimeProfile::M3g => [planar[0], 0.0, planar[1]],
        LevelRuntimeProfile::Mascot => [planar[0], planar[1], 0.0],
    }
}

/// Derives one rigid world-space placement per referenced level from the
/// exhibit board's 2D arrangement.
///
/// Mapping contract (all deterministic from the document plus recovered
/// anchors -- no ad hoc constants):
///
/// - **Plane.** Board X/Y map onto the profile's ground plane
///   ([`anchor_board_plane`]); the vertical axis is untouched.
/// - **Spacing scale.** Levels are rigid -- their rooms keep the original
///   shared coordinates -- so one scale converts board units to world units
///   for *inter-level* spacing. Each level with two or more board rooms votes
///   with the RMS ratio of its anchors' world spread to its rooms' board
///   spread (both about their own centroids); the largest vote wins so the
///   board's gaps map to at least the densest level's internal spacing. With
///   no usable vote, the editor's seeding convention (`radius / 360`) of the
///   largest level applies.
/// - **Placement.** Each level's root offset moves the centroid of its
///   referenced sections' anchors onto the centroid of those rooms' scaled
///   board positions. A level whose board rooms still sit where the editor
///   seeded them therefore lands exactly on its original coordinates -- a
///   single-level exhibit with an untouched board is pixel-identical to
///   whole-level scope.
/// - **Rotation.** None: `ExhibitLayoutV1` authors no per-room rotation, so
///   roots are pure offsets (see `compose_exhibit_scene`).
///
/// Every level referenced by `layout.rooms` must appear in `levels` with an
/// anchor for each referenced section, and all referenced levels must share
/// one runtime profile (mixed vertical axes cannot share a scene). The
/// `visible` flag is presentation state and does not affect placement.
pub fn exhibit_world_layout(
    layout: &ExhibitLayoutV1,
    levels: &[ExhibitLevelAnchors],
) -> Result<ExhibitWorldLayout, ExhibitError> {
    // First board position wins for a duplicated room reference; validation
    // reports the duplication separately.
    let mut board_rooms: BTreeMap<RoomRef, [f32; 2]> = BTreeMap::new();
    for room in &layout.rooms {
        if !room.board_position.iter().all(|value| value.is_finite()) {
            return Err(ExhibitError::InvalidNumber);
        }
        board_rooms
            .entry(room.room.clone())
            .or_insert(room.board_position);
    }
    if board_rooms.is_empty() {
        return Err(ExhibitError::Mapping(
            "the exhibit references no rooms".into(),
        ));
    }
    let mut referenced: BTreeMap<&LevelId, Vec<(usize, [f32; 2])>> = BTreeMap::new();
    for (room, board_position) in &board_rooms {
        referenced
            .entry(&room.level)
            .or_default()
            .push((room.section, *board_position));
    }
    let mut profile: Option<LevelRuntimeProfile> = None;
    struct LevelFit<'a> {
        level: &'a LevelId,
        profile: LevelRuntimeProfile,
        board_centroid: [f32; 2],
        anchor_centroid: [f32; 2],
        scale_vote: Option<f32>,
    }
    let mut fits = Vec::new();
    let mut fallback_radius = 0.0f32;
    for (level_id, rooms) in &referenced {
        let anchors = levels
            .iter()
            .find(|candidate| candidate.level == **level_id)
            .ok_or_else(|| {
                ExhibitError::Mapping(format!("exhibit level {level_id} has no recovered anchors"))
            })?;
        match profile {
            None => profile = Some(anchors.profile),
            Some(previous) if previous != anchors.profile => {
                return Err(ExhibitError::Mapping(
                    "exhibit levels mix runtime profiles".into(),
                ));
            }
            Some(_) => {}
        }
        fallback_radius = fallback_radius.max(anchors.radius.max(0.0));
        let mut board_centroid = [0.0f32; 2];
        let mut anchor_centroid = [0.0f32; 2];
        let mut planar_anchors = Vec::with_capacity(rooms.len());
        for (section, board_position) in rooms {
            let anchor = anchors.anchors.get(section).ok_or_else(|| {
                ExhibitError::Mapping(format!(
                    "exhibit level {level_id} has no anchor for section {section}"
                ))
            })?;
            let planar = anchor_board_plane(*anchor, anchors.profile);
            for axis in 0..2 {
                board_centroid[axis] += board_position[axis];
                anchor_centroid[axis] += planar[axis];
            }
            planar_anchors.push((*board_position, planar));
        }
        let count = rooms.len() as f32;
        for axis in 0..2 {
            board_centroid[axis] /= count;
            anchor_centroid[axis] /= count;
        }
        let mut board_spread = 0.0f32;
        let mut world_spread = 0.0f32;
        for (board_position, planar) in &planar_anchors {
            for axis in 0..2 {
                board_spread += (board_position[axis] - board_centroid[axis]).powi(2);
                world_spread += (planar[axis] - anchor_centroid[axis]).powi(2);
            }
        }
        fits.push(LevelFit {
            level: level_id,
            profile: anchors.profile,
            board_centroid,
            anchor_centroid,
            scale_vote: (board_spread > f32::EPSILON).then(|| (world_spread / board_spread).sqrt()),
        });
    }
    let world_per_board_unit = fits
        .iter()
        .filter_map(|fit| fit.scale_vote)
        .fold(0.0f32, f32::max);
    let world_per_board_unit = if world_per_board_unit > 0.0 {
        world_per_board_unit
    } else if fallback_radius > 0.0 {
        fallback_radius / EDITOR_BOARD_SEED_SPAN
    } else {
        1.0
    };
    let placements = fits
        .iter()
        .map(|fit| {
            let planar_offset = [
                fit.board_centroid[0] * world_per_board_unit - fit.anchor_centroid[0],
                fit.board_centroid[1] * world_per_board_unit - fit.anchor_centroid[1],
            ];
            ExhibitLevelPlacement {
                level: fit.level.clone(),
                root_offset: board_plane_offset(planar_offset, fit.profile),
            }
        })
        .collect();
    Ok(ExhibitWorldLayout {
        world_per_board_unit,
        levels: placements,
    })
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
    /// The board-to-world mapping cannot place the referenced levels.
    Mapping(String),
}

impl fmt::Display for ExhibitError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(message) => write!(formatter, "invalid exhibit JSON: {message}"),
            Self::InvalidNumber => formatter.write_str("exhibit coordinates must be finite"),
            Self::Mapping(message) => write!(formatter, "exhibit world mapping failed: {message}"),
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

    fn board_room(level: &str, section: usize, x: f32, y: f32) -> BoardRoom {
        BoardRoom {
            room: RoomRef {
                level: LevelId::new(level).unwrap(),
                section,
            },
            board_position: [x, y],
            presentation_order: 0,
            visible: true,
        }
    }

    fn layout_with_rooms(rooms: Vec<BoardRoom>) -> ExhibitLayoutV1 {
        let mut layout = sample();
        layout.entry.room = rooms[0].room.clone();
        layout.rooms = rooms;
        layout.bookmarks.clear();
        layout.routes.clear();
        layout
    }

    fn anchors(level: &str, entries: &[(usize, [f32; 3])], radius: f32) -> ExhibitLevelAnchors {
        ExhibitLevelAnchors {
            level: LevelId::new(level).unwrap(),
            profile: LevelRuntimeProfile::M3g,
            anchors: entries.iter().copied().collect(),
            radius,
        }
    }

    /// A single-level exhibit whose board still sits exactly where the editor
    /// seeded it (anchor * 360 / radius) maps back onto the level's original
    /// coordinates: root offset zero, so exhibit scope is whole-level scope.
    #[test]
    fn an_unmoved_editor_seeded_board_places_the_level_at_identity() {
        let level_anchors = [
            (0usize, [40.0f32, 3.0, -20.0]),
            (1, [-10.0, 5.0, 60.0]),
            (2, [90.0, 0.0, 10.0]),
        ];
        let radius = 120.0f32;
        let rooms = level_anchors
            .iter()
            .map(|(section, anchor)| {
                board_room(
                    "levels/l0",
                    *section,
                    anchor[0] / radius * 360.0,
                    anchor[2] / radius * 360.0,
                )
            })
            .collect();
        let layout = layout_with_rooms(rooms);
        let world =
            exhibit_world_layout(&layout, &[anchors("levels/l0", &level_anchors, radius)]).unwrap();
        assert!((world.world_per_board_unit - radius / 360.0).abs() < 1e-5);
        assert_eq!(world.levels.len(), 1);
        for component in world.levels[0].root_offset {
            assert!(component.abs() < 1e-3, "identity placement: {component}");
        }
    }

    /// Two maps arranged into disjoint board regions land in disjoint world
    /// regions: each level's anchor centroid moves onto its rooms' scaled
    /// board centroid, the vertical component stays zero, and the result only
    /// depends on the document and the recovered anchors.
    #[test]
    fn two_maps_are_placed_by_their_board_centroids_deterministically() {
        let l0 = [(0usize, [10.0f32, 2.0, 0.0]), (1, [30.0, 2.0, 0.0])];
        let l1 = [(0usize, [0.0f32, 7.0, 5.0]), (1, [0.0, 7.0, 25.0])];
        let layout = layout_with_rooms(vec![
            board_room("levels/l0", 0, -400.0, 0.0),
            board_room("levels/l0", 1, -300.0, 0.0),
            board_room("levels/l1", 0, 300.0, 0.0),
            board_room("levels/l1", 1, 400.0, 0.0),
        ]);
        let inputs = [
            anchors("levels/l0", &l0, 40.0),
            anchors("levels/l1", &l1, 40.0),
        ];
        let world = exhibit_world_layout(&layout, &inputs).unwrap();
        // Board spread 50 vs world spread 10 for both levels: scale 0.2.
        assert!((world.world_per_board_unit - 0.2).abs() < 1e-5);
        let by_level: std::collections::BTreeMap<_, _> = world
            .levels
            .iter()
            .map(|placement| (placement.level.as_str().to_owned(), placement.root_offset))
            .collect();
        let l0_offset = by_level["levels/l0"];
        let l1_offset = by_level["levels/l1"];
        // l0 centroid (20, 0) -> board centroid (-350, 0) * 0.2 = (-70, 0).
        assert!((l0_offset[0] - (-90.0)).abs() < 1e-3);
        assert!((l0_offset[2] - 0.0).abs() < 1e-3);
        // l1 centroid (0, 15) -> (70, 0): offset (70, .., -15).
        assert!((l1_offset[0] - 70.0).abs() < 1e-3);
        assert!((l1_offset[2] - (-15.0)).abs() < 1e-3);
        // Vertical policy: levels keep their recovered height.
        assert_eq!(l0_offset[1], 0.0);
        assert_eq!(l1_offset[1], 0.0);
        // Determinism: identical inputs, identical placement.
        assert_eq!(world, exhibit_world_layout(&layout, &inputs).unwrap());
    }

    /// Single-room levels cannot vote on spacing; the editor's seeding
    /// convention (largest radius / 360) applies so the distance between the
    /// two maps still follows the board deterministically.
    #[test]
    fn single_room_levels_fall_back_to_the_editor_seeding_scale() {
        let layout = layout_with_rooms(vec![
            board_room("levels/l0", 0, -360.0, 0.0),
            board_room("levels/l1", 0, 360.0, 0.0),
        ]);
        let world = exhibit_world_layout(
            &layout,
            &[
                anchors("levels/l0", &[(0, [0.0; 3])], 90.0),
                anchors("levels/l1", &[(0, [0.0; 3])], 72.0),
            ],
        )
        .unwrap();
        assert!((world.world_per_board_unit - 0.25).abs() < 1e-6);
        let spread = world.levels[1].root_offset[0] - world.levels[0].root_offset[0];
        assert!((spread - 180.0).abs() < 1e-3);
    }

    /// Referenced levels without recovered anchors, missing sections, and
    /// mixed runtime profiles are mapping errors, not silent misplacements.
    #[test]
    fn world_mapping_rejects_missing_levels_sections_and_mixed_profiles() {
        let layout = layout_with_rooms(vec![board_room("levels/l0", 0, 0.0, 0.0)]);
        assert!(matches!(
            exhibit_world_layout(&layout, &[]),
            Err(ExhibitError::Mapping(_))
        ));
        assert!(matches!(
            exhibit_world_layout(&layout, &[anchors("levels/l0", &[(3, [0.0; 3])], 1.0)]),
            Err(ExhibitError::Mapping(_))
        ));
        let two_levels = layout_with_rooms(vec![
            board_room("levels/l0", 0, 0.0, 0.0),
            board_room("levels/l1", 0, 100.0, 0.0),
        ]);
        let mut mascot = anchors("levels/l1", &[(0, [0.0; 3])], 1.0);
        mascot.profile = LevelRuntimeProfile::Mascot;
        assert!(matches!(
            exhibit_world_layout(
                &two_levels,
                &[anchors("levels/l0", &[(0, [0.0; 3])], 1.0), mascot],
            ),
            Err(ExhibitError::Mapping(_))
        ));
        let mut bad = layout_with_rooms(vec![board_room("levels/l0", 0, f32::NAN, 0.0)]);
        bad.rooms[0].board_position = [f32::NAN, 0.0];
        assert_eq!(
            exhibit_world_layout(&bad, &[anchors("levels/l0", &[(0, [0.0; 3])], 1.0)]),
            Err(ExhibitError::InvalidNumber)
        );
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
