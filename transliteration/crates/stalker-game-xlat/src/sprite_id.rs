//! Transliterated from `java/src/main/java/defpackage/SpriteId.java`.
//!
//! Reviewed sprite/composite record indices into the `/d` pack.

/// Dialogue screen panel.
pub const DIALOGUE_PANEL: i32 = 1;

/// Shared bar behind soft keys, the bottom HUD, and map labels.
pub const SOFT_KEY_BAR: i32 = 7;

/// Weapon readout drawn alongside the soft keys.
pub const WEAPON_READOUT: i32 = 8;

/// Health and directional-damage overlay.
pub const HEALTH_OVERLAY: i32 = 10;

/// Radiation bar.
pub const RADIATION_BAR: i32 = 11;

/// Bottom HUD strip.
pub const BOTTOM_HUD: i32 = 12;

/// Outline drawn around the selected item in a carousel.
pub const ITEM_SELECTION_OUTLINE: i32 = 32;

/// Dialogue speaker area drawn with [`DIALOGUE_PANEL`].
pub const DIALOGUE_SPEAKER_AREA: i32 = 34;

/// Equipment screen background, reused by the health overlay's anchor.
pub const EQUIPMENT_BACKGROUND: i32 = 37;

/// Equipment slot anchors; part indices are the slot positions.
pub const EQUIPMENT_SLOT_PANEL: i32 = 38;

/// World map background.
pub const WORLD_MAP: i32 = 39;

/// World-map location marker composite.
pub const MAP_LOCATION_MARKERS: i32 = 40;

/// Character screen panel.
pub const CHARACTER_PANEL: i32 = 41;

/// Character screen statistics rows.
pub const CHARACTER_STAT_ROWS: i32 = 42;

/// Frame used by scrollable content screens and the opening narrative.
pub const CONTENT_FRAME: i32 = 43;

/// Frame used by the list menu.
pub const LIST_FRAME: i32 = 44;

/// Item transfer screen panel.
pub const TRANSFER_PANEL: i32 = 45;

/// Item transfer screen counterparty area.
pub const TRANSFER_COUNTERPARTY: i32 = 46;

/// Trade screen panel.
pub const TRADE_PANEL: i32 = 47;

/// Shared inventory panel; parts anchor both item carousels.
pub const INVENTORY_PANEL: i32 = 48;

/// Composite whose parts define the dialog chrome geometry.
pub const DIALOG_FRAME: i32 = 49;

/// Row marker drawn by settings and save-slot framed screens.
pub const SETTINGS_ROW_MARKER: i32 = 22;

/// World-map marker for an unvisited location.
pub const MAP_MARKER_UNVISITED: i32 = 57;

/// World-map marker for the current location.
pub const MAP_MARKER_CURRENT: i32 = 58;

/// Marker animated along a route during map travel.
pub const MAP_TRAVEL_MARKER: i32 = 60;

/// Transfer and trade weight readout.
pub const TRANSFER_WEIGHT_READOUT: i32 = 81;

/// Item transfer action row.
pub const TRANSFER_ACTION_ROW: i32 = 90;

/// Trade price readout.
pub const TRADE_PRICE_READOUT: i32 = 95;

/// Glyph shown beside a non-negative character statistic.
pub const STAT_POSITIVE_GLYPH: i32 = 104;

/// Glyph shown beside a negative character statistic.
pub const STAT_NEGATIVE_GLYPH: i32 = 156;

/// Number of aim-reticle animation frames read from `/g2d`.
pub const AIM_RETICLE_FRAME_COUNT: i32 = 3;

/// The sentinel meaning "no sprite"; drawing and measuring both short-circuit.
pub const MISSING: i32 = -2;
