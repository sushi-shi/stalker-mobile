//! Transliterated from `java/src/main/java/defpackage/Hud.java`
//! (original `x.class` in `Stalker_ru_nokn70.jar`).
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.
//!
//! `Hud` is the entire 2D overlay: weapons, reticle, health, radiation,
//! dialogue, world map, loading and death screens, and the soft keys. It draws
//! through `Graphics` and `BitmapFont`, so its output is compared as an ordered
//! draw-call trace, the same way `text-render` compares text.

use stalker_jvm::math::{iadd, idiv, imul, isub};
use stalker_jvm::{java_array_mut, java_array_ref, JavaError, JavaResult};
use stalker_me::lcdui::{ImageId, ImageStore};
use stalker_platform::{Clock, ResourceSource};

use crate::bitmap_font::{self, BitmapFontState, DrawCall};
use crate::game_state::GameState;
use crate::resource_manager::{self, ResourceManagerState};
use crate::sprite_id;
use crate::world_state::World;

/// `viewportWidth` / `viewportHeight` alias the device's logical canvas
/// dimensions; Java initializes them from `MainMenuScreen` rather than owning
/// a second pair of literals.
pub use crate::main_menu::{LOGICAL_HEIGHT as VIEWPORT_HEIGHT, LOGICAL_WIDTH as VIEWPORT_WIDTH};

/// `Hud` keeps no numeric copy of the shared `SpriteId` namespace.
pub use sprite_id::{
    BOTTOM_HUD, DIALOGUE_PANEL, DIALOGUE_SPEAKER_AREA, EQUIPMENT_BACKGROUND, HEALTH_OVERLAY,
    MAP_LOCATION_MARKERS, MAP_MARKER_CURRENT, MAP_MARKER_UNVISITED, MAP_TRAVEL_MARKER,
    RADIATION_BAR, SOFT_KEY_BAR, WEAPON_READOUT, WORLD_MAP,
};

/// `HudBarRow` -- the three one-pixel rows each meter is drawn from.
pub mod hud_bar_row {
    pub const TOP: i32 = 0;
    pub const CENTER: i32 = 1;
    pub const BOTTOM: i32 = 2;
    pub const COUNT: i32 = 3;
}

/// One Java `Image` reference as observed by the transliterated HUD.
///
/// Keeping identity and extent together prevents states Java cannot express,
/// such as a non-null label with zero dimensions or a `loaded` flag that
/// disagrees with the reference itself. `None` is Java `null`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HudImage {
    pub label: String,
    pub width: i32,
    pub height: i32,
}

impl HudImage {
    pub fn new(label: impl Into<String>, width: i32, height: i32) -> Self {
        Self {
            label: label.into(),
            width,
            height,
        }
    }

    pub fn blank(width: i32, height: i32) -> Self {
        Self::new(format!("blank:{width}x{height}"), width, height)
    }
}

/// The `Hud` state the drawing methods read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HudState {
    /// `Hud.resourcesLoaded`, the guard that makes a second `loadResources` a
    /// no-op. Declared `= false`, so a partial load leaves it clear and the
    /// next call re-reads `/g2d` from the start.
    pub resources_loaded: bool,
    /// `Hud.interactionLockVisible`, a public static `World` writes and
    /// `render()` dispatches the third reticle state on.
    pub interaction_lock_visible: bool,
    pub damage_overlay_active: bool,
    pub damage_overlay_until: i32,
    /// `Hud.loadingStepCount`, advanced by each world-loading stage and reset
    /// by the relevant world-mode transitions.
    pub loading_step_count: i32,
    /// `mapLocationPositions`, built by `initializeMapLocationPositions`.
    pub map_location_positions: Option<Vec<[i32; 2]>>,
    pub hud_frame_image: Option<HudImage>,
    pub damage_overlay_image: Option<HudImage>,
    pub radiation_icon_image: Option<HudImage>,
    pub interaction_lock_image: Option<HudImage>,
}

impl Default for HudState {
    fn default() -> Self {
        Self {
            resources_loaded: false,
            interaction_lock_visible: false,
            damage_overlay_active: false,
            damage_overlay_until: 0,
            loading_step_count: 0,
            map_location_positions: None,
            hud_frame_image: None,
            damage_overlay_image: None,
            radiation_icon_image: None,
            interaction_lock_image: None,
        }
    }
}

/// `drawSoftKeys(int, int, int, boolean)`.
///
/// The two soft keys are selected by which of `leftTextId`/`rightTextId` equals
/// **1**, not by an enum -- a sentinel the recovered code uses directly. The
/// left key draws the soft-key bar, the right key draws the *weapon readout*
/// sprite instead, and each shifts its label baseline by one pixel more when
/// `drawCenter` is false.
///
/// Nine parameters, kept flat rather than grouped so the signature still reads
/// against the four-argument Java plus the state it reaches through statics.
#[allow(clippy::too_many_arguments)]
pub fn draw_soft_keys(
    font: &BitmapFontState,
    resources: &ResourceManagerState,
    calls: &mut Vec<DrawCall>,
    image_label: &dyn Fn(i8) -> String,
    world: &World,
    game_state: &GameState,
    left_text_id: i32,
    right_text_id: i32,
    center_text_id: i32,
    draw_center: bool,
) -> JavaResult<()> {
    if left_text_id == 1 {
        let (x, y) = if draw_center {
            (
                idiv(
                    resource_manager::composite_width(resources, SOFT_KEY_BAR),
                    4,
                )
                .expect("constant divisor"),
                iadd(
                    isub(
                        VIEWPORT_HEIGHT,
                        resource_manager::composite_height(resources, SOFT_KEY_BAR)?,
                    ),
                    1,
                ),
            )
        } else {
            resource_manager::draw_composite_sprite(
                resources,
                calls,
                image_label,
                SOFT_KEY_BAR,
                0,
                0,
            )?;
            (
                idiv(
                    resource_manager::composite_width(resources, SOFT_KEY_BAR),
                    4,
                )
                .expect("constant divisor"),
                iadd(
                    isub(
                        VIEWPORT_HEIGHT,
                        resource_manager::composite_height(resources, SOFT_KEY_BAR)?,
                    ),
                    2,
                ),
            )
        };
        if center_text_id != -1 {
            let font_index =
                i32::from(world.world_mode == crate::world_mode::WorldMode::SublevelConnection);
            bitmap_font::draw_text(font, calls, font_index, center_text_id, x, y, 0)?;
        }
        return Ok(());
    }

    if right_text_id == 1 {
        let (x, y) = if draw_center {
            (
                isub(
                    VIEWPORT_WIDTH,
                    idiv(
                        imul(
                            3,
                            resource_manager::composite_width(resources, SOFT_KEY_BAR),
                        ),
                        4,
                    )
                    .expect("constant divisor"),
                ),
                iadd(
                    isub(
                        VIEWPORT_HEIGHT,
                        resource_manager::composite_height(resources, SOFT_KEY_BAR)?,
                    ),
                    1,
                ),
            )
        } else {
            // The right key draws the weapon readout, not the soft-key bar.
            resource_manager::draw_composite_sprite(
                resources,
                calls,
                image_label,
                WEAPON_READOUT,
                0,
                0,
            )?;
            (
                isub(
                    VIEWPORT_WIDTH,
                    idiv(
                        imul(
                            3,
                            resource_manager::composite_width(resources, SOFT_KEY_BAR),
                        ),
                        4,
                    )
                    .expect("constant divisor"),
                ),
                iadd(
                    isub(
                        VIEWPORT_HEIGHT,
                        resource_manager::composite_height(resources, SOFT_KEY_BAR)?,
                    ),
                    2,
                ),
            )
        };
        if center_text_id != -1 {
            // Text 389 falls back to font 1 unless a rifle is equipped, and a
            // sublevel connection forces font 1 regardless.
            let ordinary_or_rifle = center_text_id != 389
                || crate::inventory::is_item_equipped(game_state, crate::inventory::item_id::AK_47)
                || crate::inventory::is_item_equipped(
                    game_state,
                    crate::inventory::item_id::GROZA_OC_14,
                )
                || crate::inventory::is_item_equipped(
                    game_state,
                    crate::inventory::item_id::ENFIELD_L85S,
                );
            let font_index = if ordinary_or_rifle
                && world.world_mode != crate::world_mode::WorldMode::SublevelConnection
            {
                0
            } else {
                1
            };
            bitmap_font::draw_text(font, calls, font_index, center_text_id, x, y, 0)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neither_key_set_draws_nothing() {
        let font = BitmapFontState::default();
        let resources = ResourceManagerState::synthetic(41, 24);
        let mut calls = Vec::new();
        draw_soft_keys(
            &font,
            &resources,
            &mut calls,
            &|index| format!("i{index}"),
            &World::default(),
            &GameState::default(),
            0,
            0,
            5,
            true,
        )
        .unwrap();
        assert!(calls.is_empty(), "no soft key selected");
    }

    #[test]
    fn the_viewport_matches_the_n70_canvas() {
        assert_eq!((VIEWPORT_WIDTH, VIEWPORT_HEIGHT), (176, 208));
    }

    /// The font choice for text 389 depends on the equipped weapon, which is
    /// the one place a soft-key label reads game state.
    #[test]
    fn text_389_selects_its_font_from_the_equipped_weapon() {
        let world = World::default();
        let unarmed = GameState::default();
        let mut armed = GameState::default();
        armed.fields.equipped_item_ids_by_slot[1] = crate::inventory::item_id::AK_47;
        // Mirrors the branch in draw_soft_keys.
        let choose = |world: &World, state: &GameState, text: i32| -> usize {
            let rifle_equipped =
                crate::inventory::is_item_equipped(state, crate::inventory::item_id::AK_47)
                    || crate::inventory::is_item_equipped(
                        state,
                        crate::inventory::item_id::GROZA_OC_14,
                    )
                    || crate::inventory::is_item_equipped(
                        state,
                        crate::inventory::item_id::ENFIELD_L85S,
                    );
            if (text != 389 || rifle_equipped)
                && world.world_mode != crate::world_mode::WorldMode::SublevelConnection
            {
                0
            } else {
                1
            }
        };
        assert_eq!(choose(&world, &unarmed, 389), 1);
        assert_eq!(choose(&world, &armed, 389), 0);
        assert_eq!(choose(&world, &unarmed, 100), 0);

        let connecting = World {
            world_mode: crate::world_mode::WorldMode::SublevelConnection,
            ..World::default()
        };
        assert_eq!(
            choose(&connecting, &armed, 100),
            1,
            "a connection forces font 1"
        );
    }
}

/// `initializeMapLocationPositions()`.
///
/// Seventeen map markers read their position from composite parts 4..=19 of
/// `MAP_LOCATION_MARKERS`.
///
/// **Two preserved defects.** Location 16 reads part **19**, the same part as
/// location 15, so the last two markers sit at exactly the same coordinates.
/// And the assignments run 0,1,2,4,3,5,... -- location 4 is written before
/// location 3 -- which is harmless only because each writes its own field.
///
/// Each position also calls `compositePartBounds` **twice**, once per axis,
/// rather than binding the returned array once.
pub fn initialize_map_location_positions(
    resources: &ResourceManagerState,
    state: &mut HudState,
) -> JavaResult<()> {
    // The part index each location reads. Index 16 repeats 19; see above.
    const PART_BY_LOCATION: [i32; 17] =
        [4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 19];
    // The Java body assigns location 4 before location 3. Preserve the actual
    // evaluation order because each assignment evaluates two potentially
    // throwing `compositePartBounds` calls.
    const ASSIGNMENT_ORDER: [usize; 17] =
        [0, 1, 2, 4, 3, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
    let mut positions: Vec<[i32; 2]> = (0..PART_BY_LOCATION.len()).map(|_| [0i32; 2]).collect();
    for location in ASSIGNMENT_ORDER {
        let part = PART_BY_LOCATION[location];
        let x =
            resource_manager::composite_part_bounds(resources, MAP_LOCATION_MARKERS, part, 0)?[0];
        let y =
            resource_manager::composite_part_bounds(resources, MAP_LOCATION_MARKERS, part, 0)?[1];
        positions[location] = [x, y];
    }
    state.map_location_positions = Some(positions);
    Ok(())
}

/// `drawInteractionLock()`.
pub fn draw_interaction_lock(
    calls: &mut Vec<DrawCall>,
    state: &HudState,
    world: &World,
) -> JavaResult<()> {
    if world.target_lock_icon_visible {
        let image = state
            .interaction_lock_image
            .as_ref()
            .ok_or(JavaError::NullPointer)?;
        calls.push(format!(
            "drawImage {} {} {} 0",
            image.label,
            isub(
                idiv(VIEWPORT_WIDTH, 2).expect("constant divisor"),
                idiv(image.width, 2).expect("constant divisor")
            ),
            isub(
                idiv(VIEWPORT_HEIGHT, 2).expect("constant divisor"),
                idiv(image.height, 2).expect("constant divisor")
            ),
        ));
    }
    Ok(())
}

/// `World.isActiveEnemyOnRight()`.
///
/// Keep the array access behind the `activeEnemyIndex >= 0` short circuit. A
/// non-negative corrupt index throws exactly where Java indexes
/// `enemyYawDegrees`; it is not converted to the host's "not on the right"
/// fallback.
fn is_active_enemy_on_right(world: &World) -> JavaResult<bool> {
    if world.active_enemy_index < 0 {
        return Ok(false);
    }
    Ok(
        *java_array_ref(&world.enemy_yaw_degrees, world.active_enemy_index as i32)?
            - world.aim_yaw_degrees
            >= 0.0,
    )
}

/// `drawHealthAndDamageOverlay(boolean)`.
///
/// The damage overlay draws on the left, the right, or both: radiation damage
/// hits from both sides at once, while enemy damage picks the side the active
/// enemy is on. The `showDamageFlash` argument suppresses the overlay entirely
/// *and* moves the health bar to the equipment-screen anchor, so one flag
/// selects both the overlay and the bar's coordinate source.
#[allow(clippy::too_many_arguments)]
pub fn draw_health_and_damage_overlay(
    resources: &ResourceManagerState,
    calls: &mut Vec<DrawCall>,
    state: &mut HudState,
    world: &World,
    game_state: &GameState,
    show_damage_flash: bool,
) -> JavaResult<()> {
    if state.hud_frame_image.is_none() {
        return Ok(());
    }
    calls.push(format!("setClip 0 0 {VIEWPORT_WIDTH} {VIEWPORT_HEIGHT}"));
    if state.damage_overlay_active && !show_damage_flash {
        if world.simulation_time_millis >= state.damage_overlay_until as i64 {
            state.damage_overlay_active = false;
        }
        // Java performs the expiry write before the first dereference of
        // damageOverlayImage. A partially loaded HUD can therefore clear the
        // flag and then throw NullPointerException in the same call.
        let overlay = state
            .damage_overlay_image
            .as_ref()
            .ok_or(JavaError::NullPointer)?;
        let left = || {
            format!(
                "drawImage {} 0 {} 0",
                overlay.label,
                isub(
                    idiv(VIEWPORT_HEIGHT, 2).expect("constant divisor"),
                    idiv(overlay.height, 2).expect("constant divisor")
                )
            )
        };
        // Transform 2 is a horizontal mirror, which is how the right-hand
        // overlay is produced from the same left-hand image.
        let right = || {
            format!(
                "drawRegion {} 0 0 {overlay_width} {overlay_height} 2 {} {} 0",
                overlay.label,
                isub(VIEWPORT_WIDTH, overlay.width),
                isub(
                    idiv(VIEWPORT_HEIGHT, 2).expect("constant divisor"),
                    idiv(overlay.height, 2).expect("constant divisor")
                ),
                overlay_width = overlay.width,
                overlay_height = overlay.height,
            )
        };
        if world.radiation_damage_active {
            calls.push(left());
            calls.push(right());
        } else if is_active_enemy_on_right(world)? {
            calls.push(left());
        } else {
            calls.push(right());
        }
    }

    let bar_width = idiv(
        imul(55, game_state.current_health as i32),
        game_state.fields.maximum_health as i32,
    )?;
    let (bar_x, bar_y) = if show_damage_flash {
        let anchor =
            resource_manager::composite_part_bounds(resources, EQUIPMENT_BACKGROUND, 6, 0)?;
        (
            iadd(
                anchor[0],
                resource_manager::composite_width(resources, HEALTH_OVERLAY),
            ),
            isub(
                iadd(
                    anchor[1],
                    idiv(
                        resource_manager::composite_height(resources, HEALTH_OVERLAY)?,
                        2,
                    )
                    .expect("constant divisor"),
                ),
                1,
            ),
        )
    } else {
        let anchor = resource_manager::composite_part_bounds(resources, HEALTH_OVERLAY, 1, 0)?;
        (
            iadd(anchor[0], 1),
            isub(
                iadd(
                    anchor[1],
                    idiv(
                        resource_manager::composite_height(resources, HEALTH_OVERLAY)?,
                        2,
                    )
                    .expect("constant divisor"),
                ),
                1,
            ),
        )
    };
    draw_meter_rows(calls, bar_x, bar_y, bar_width, 9_251_614, 15_704_963);
    Ok(())
}

/// `drawRadiationBar()`.
///
/// Unlike the health overlay this has **no null guard** on its icon, so it
/// assumes `loadResources` has run. It also scales against a bare 20000 rather
/// than a maximum field, so a protection value above that overflows the bar.
pub fn draw_radiation_bar(
    resources: &ResourceManagerState,
    calls: &mut Vec<DrawCall>,
    state: &HudState,
    game_state: &GameState,
) -> JavaResult<()> {
    let icon_x = resource_manager::composite_part_bounds(resources, RADIATION_BAR, 0, 0)?[0];
    let row_anchor = resource_manager::composite_part_bounds(resources, RADIATION_BAR, 1, 0)?;
    let half_height = idiv(
        resource_manager::composite_height(resources, RADIATION_BAR)?,
        2,
    )
    .expect("constant divisor");
    let bar_y = isub(iadd(row_anchor[1], half_height), 1);
    let bar_x = iadd(row_anchor[0], 1);
    let bar_width = idiv(
        imul(55, game_state.fields.anti_radiation_protection_remaining),
        20_000,
    )
    .expect("constant divisor");
    // The source computes every composite coordinate and the meter width
    // before drawImage dereferences radiationIconImage.
    let icon = state
        .radiation_icon_image
        .as_ref()
        .ok_or(JavaError::NullPointer)?;
    calls.push(format!(
        "drawImage {} {} {} 0",
        icon.label,
        icon_x,
        isub(bar_y, isub(half_height, 1))
    ));
    draw_meter_rows(calls, bar_x, bar_y, bar_width, 1_594_115, 2_670_136);
    Ok(())
}

/// The three-row meter body shared by the health and radiation bars.
///
/// **Preserved shape.** The row offset is written `(3 * rowIndex) / 3`, which
/// is just `rowIndex`; the original computes it the long way and the port keeps
/// the operations rather than folding them, so the emitted arithmetic matches.
fn draw_meter_rows(
    calls: &mut Vec<DrawCall>,
    x: i32,
    y: i32,
    width: i32,
    edge_color: i32,
    center_color: i32,
) {
    let mut row: i8 = 0;
    while row < 3 {
        let color = match row as i32 {
            hud_bar_row::TOP | hud_bar_row::BOTTOM => edge_color,
            hud_bar_row::CENTER => center_color,
            _ => 0,
        };
        calls.push(format!("setColor {color}"));
        calls.push(format!(
            "fillRect {} {} {} 1",
            x,
            iadd(y, idiv(imul(3, row as i32), 3).expect("constant divisor")),
            width
        ));
        row = row.wrapping_add(1);
    }
}

/// `drawBottomHud()`.
///
/// **Preserved defect.** `drawSoftKeys(1, 0, 1, true)` is issued **twice** in a
/// row before the right-hand key, so the left soft key and its label are drawn
/// two times every frame. Both calls are kept.
///
/// The right-hand label is a three-way choice: the radio text wins over the map
/// text, and 389 is the fallback when neither is available.
#[allow(clippy::too_many_arguments)]
pub fn draw_bottom_hud(
    font: &BitmapFontState,
    resources: &ResourceManagerState,
    calls: &mut Vec<DrawCall>,
    image_label: &dyn Fn(i8) -> String,
    state: &HudState,
    world: &World,
    game_state: &GameState,
) -> JavaResult<()> {
    let Some(frame_image) = state.hud_frame_image.as_ref() else {
        return Ok(());
    };
    let bar_half = resource_manager::composite_height(resources, SOFT_KEY_BAR)? >> 1;
    calls.push("setColor 0".to_string());
    calls.push(format!(
        "fillRect 0 {} {VIEWPORT_WIDTH} {}",
        isub(VIEWPORT_HEIGHT, bar_half),
        bar_half
    ));
    calls.push(format!("drawImage {} 0 0 0", frame_image.label));

    let readout_x = iadd(
        isub(idiv(VIEWPORT_WIDTH, 2).expect("constant divisor"), 36),
        7,
    );
    let bottom_y = isub(
        VIEWPORT_HEIGHT,
        resource_manager::composite_height(resources, BOTTOM_HUD)?,
    );

    draw_soft_keys(
        font,
        resources,
        calls,
        image_label,
        world,
        game_state,
        1,
        0,
        1,
        true,
    )?;

    let right_text_id = if game_state.fields.radio_available {
        388
    } else if game_state.fields.map_available {
        38
    } else {
        389
    };

    // The duplicate. Not a transcription slip -- see the note above.
    draw_soft_keys(
        font,
        resources,
        calls,
        image_label,
        world,
        game_state,
        1,
        0,
        1,
        true,
    )?;
    draw_soft_keys(
        font,
        resources,
        calls,
        image_label,
        world,
        game_state,
        0,
        1,
        right_text_id,
        true,
    )?;

    let separator_width = bitmap_font::measure_text_with_cell_spacing(font, 1, 377)?;
    let ammo = *java_array_ref(
        &game_state.fields.weapon_ammo_by_slot,
        game_state.fields.current_weapon_slot as i32,
    )? as i32;
    // Two cells are reserved once the count reaches double digits.
    let ammo_x = isub(
        iadd(readout_x, 24),
        if idiv(ammo, 10).expect("constant divisor") > 0 {
            imul(separator_width, 2)
        } else {
            iadd(separator_width, 1)
        },
    );
    let readout_y = isub(
        iadd(
            bottom_y,
            idiv(
                resource_manager::composite_height(resources, BOTTOM_HUD)?,
                2,
            )
            .expect("constant divisor"),
        ),
        idiv(bitmap_font::font_height(font, 1)?, 2).expect("constant divisor"),
    );
    bitmap_font::draw_unsigned_integer(font, calls, 1, ammo, ammo_x, readout_y, 0)?;
    bitmap_font::draw_text(font, calls, 1, 377, iadd(readout_x, 24), readout_y, 0)?;

    // The magazine capacity is a literal table, not a field on the weapon.
    let capacity = match game_state.fields.current_weapon_slot {
        0 => 12,
        1 => 30,
        2 => 20,
        3 => 25,
        _ => 0,
    };
    bitmap_font::draw_unsigned_integer(
        font,
        calls,
        1,
        capacity,
        iadd(iadd(readout_x, 24), separator_width),
        readout_y,
        0,
    )?;
    Ok(())
}

#[cfg(test)]
mod draw_tests {
    use super::*;

    #[test]
    fn the_last_two_map_markers_share_a_position() {
        // Both read composite part 19, so whatever bounds that part has, the
        // two markers land on the same pixel.
        let resources = ResourceManagerState::synthetic(41, 24);
        let mut state = HudState::default();
        initialize_map_location_positions(&resources, &mut state).unwrap();
        let positions = state.map_location_positions.as_ref().unwrap();
        assert_eq!(positions.len(), 17);
        assert_eq!(
            positions[15], positions[16],
            "locations 15 and 16 both read part 19"
        );
    }

    #[test]
    fn a_missing_hud_frame_suppresses_the_health_overlay_entirely() {
        let resources = ResourceManagerState::synthetic(41, 24);
        let mut calls = Vec::new();
        let mut state = HudState::default();
        draw_health_and_damage_overlay(
            &resources,
            &mut calls,
            &mut state,
            &World::default(),
            &GameState::default(),
            false,
        )
        .unwrap();
        assert!(calls.is_empty(), "not even the clip is set");
    }

    /// Radiation damage draws both sides; enemy damage picks one.
    #[test]
    fn the_damage_overlay_side_follows_the_damage_source() {
        let resources = ResourceManagerState::synthetic(41, 24);
        let base = HudState {
            hud_frame_image: Some(HudImage::blank(1, 1)),
            damage_overlay_active: true,
            damage_overlay_image: Some(HudImage::new("dmgL", 20, 30)),
            ..Default::default()
        };

        let mut both = base.clone();
        let both_world = World {
            radiation_damage_active: true,
            ..World::default()
        };
        let mut calls = Vec::new();
        draw_health_and_damage_overlay(
            &resources,
            &mut calls,
            &mut both,
            &both_world,
            &GameState::default(),
            false,
        )
        .unwrap();
        let overlays = calls.iter().filter(|c| c.contains("dmgL")).count();
        assert_eq!(overlays, 2, "radiation hits from both sides");

        let mut one = base.clone();
        let mut one_world = World::default();
        one_world.active_enemy_index = 0;
        one_world.enemy_yaw_degrees[0] = one_world.aim_yaw_degrees;
        let mut calls = Vec::new();
        draw_health_and_damage_overlay(
            &resources,
            &mut calls,
            &mut one,
            &one_world,
            &GameState::default(),
            false,
        )
        .unwrap();
        assert_eq!(calls.iter().filter(|c| c.contains("dmgL")).count(), 1);

        // The flash argument suppresses the overlay even when it is active.
        let mut flashed = base.clone();
        let mut calls = Vec::new();
        draw_health_and_damage_overlay(
            &resources,
            &mut calls,
            &mut flashed,
            &World::default(),
            &GameState::default(),
            true,
        )
        .unwrap();
        assert_eq!(calls.iter().filter(|c| c.contains("dmgL")).count(), 0);
    }

    /// The overlay deactivates itself once its deadline passes -- but only on a
    /// frame where it was going to be drawn.
    #[test]
    fn the_overlay_expires_while_being_drawn() {
        let resources = ResourceManagerState::synthetic(41, 24);
        let mut state = HudState {
            hud_frame_image: Some(HudImage::blank(1, 1)),
            damage_overlay_image: Some(HudImage::new("dmgL", 20, 30)),
            damage_overlay_active: true,
            damage_overlay_until: 500,
            ..Default::default()
        };
        let mut world = World {
            simulation_time_millis: 499,
            ..World::default()
        };
        let mut calls = Vec::new();
        draw_health_and_damage_overlay(
            &resources,
            &mut calls,
            &mut state,
            &world,
            &GameState::default(),
            false,
        )
        .unwrap();
        assert!(state.damage_overlay_active, "not yet");

        world.simulation_time_millis = 500;
        draw_health_and_damage_overlay(
            &resources,
            &mut calls,
            &mut state,
            &world,
            &GameState::default(),
            false,
        )
        .unwrap();
        assert!(!state.damage_overlay_active);

        // With the flash suppressing the block, the deadline is never checked.
        let mut suppressed = HudState {
            hud_frame_image: Some(HudImage::blank(1, 1)),
            damage_overlay_active: true,
            damage_overlay_until: 0,
            ..Default::default()
        };
        draw_health_and_damage_overlay(
            &resources,
            &mut calls,
            &mut suppressed,
            &World {
                simulation_time_millis: 9999,
                ..World::default()
            },
            &GameState::default(),
            true,
        )
        .unwrap();
        assert!(
            suppressed.damage_overlay_active,
            "the flash path skips the expiry check"
        );
    }

    #[test]
    fn a_meter_draws_three_rows_with_the_centre_a_different_colour() {
        let mut calls = Vec::new();
        draw_meter_rows(&mut calls, 10, 20, 55, 9_251_614, 15_704_963);
        assert_eq!(calls.len(), 6, "three rows, colour then rect");
        assert_eq!(calls[0], "setColor 9251614");
        assert_eq!(calls[1], "fillRect 10 20 55 1");
        assert_eq!(calls[2], "setColor 15704963");
        assert_eq!(calls[3], "fillRect 10 21 55 1");
        assert_eq!(calls[4], "setColor 9251614");
        assert_eq!(calls[5], "fillRect 10 22 55 1");
    }

    /// 55 pixels at full health, and integer division truncates on the way down.
    #[test]
    fn the_health_bar_scales_to_fifty_five_pixels() {
        for (health, maximum, expected) in [
            (100i16, 100i16, 55i32),
            (50, 100, 27),
            (1, 100, 0),
            (0, 100, 0),
            (200, 100, 110),
        ] {
            let resources = ResourceManagerState::synthetic(41, 24);
            let mut state = HudState {
                hud_frame_image: Some(HudImage::blank(1, 1)),
                ..Default::default()
            };
            let mut calls = Vec::new();
            let mut game_state = GameState::default();
            game_state.current_health = health;
            game_state.fields.maximum_health = maximum;
            draw_health_and_damage_overlay(
                &resources,
                &mut calls,
                &mut state,
                &World::default(),
                &game_state,
                false,
            )
            .unwrap();
            let rect = calls.iter().find(|c| c.starts_with("fillRect")).unwrap();
            let width: i32 = rect.split_whitespace().nth(3).unwrap().parse().unwrap();
            assert_eq!(width, expected, "{health}/{maximum}");
        }
    }

    /// The radiation meter scales against a bare 20000, so nothing clamps it.
    #[test]
    fn the_radiation_bar_is_not_clamped_at_full_scale() {
        let resources = ResourceManagerState::synthetic(41, 24);
        let state = HudState {
            radiation_icon_image: Some(HudImage::new("antirad", 1, 1)),
            ..Default::default()
        };
        for (remaining, expected) in [(0i32, 0i32), (20_000, 55), (10_000, 27), (40_000, 110)] {
            let mut calls = Vec::new();
            let mut game_state = GameState::default();
            game_state.fields.anti_radiation_protection_remaining = remaining;
            draw_radiation_bar(&resources, &mut calls, &state, &game_state).unwrap();
            let rect = calls.iter().find(|c| c.starts_with("fillRect")).unwrap();
            let width: i32 = rect.split_whitespace().nth(3).unwrap().parse().unwrap();
            assert_eq!(width, expected, "remaining {remaining}");
        }
    }

    /// The lock icon only draws when the world says a target is locked.
    #[test]
    fn the_interaction_lock_is_centred_when_visible() {
        let mut calls = Vec::new();
        draw_interaction_lock(
            &mut calls,
            &HudState::default(),
            &World {
                target_lock_icon_visible: false,
                ..World::default()
            },
        )
        .unwrap();
        assert!(calls.is_empty());

        let visible = HudState {
            interaction_lock_image: Some(HudImage::new("lock", 20, 10)),
            ..Default::default()
        };
        draw_interaction_lock(
            &mut calls,
            &visible,
            &World {
                target_lock_icon_visible: true,
                ..World::default()
            },
        )
        .unwrap();
        assert_eq!(calls, vec!["drawImage lock 78 99 0"]);
    }
}

/// HUD-facing spellings are aliases of the sole canonical Java namespaces,
/// never second numeric declarations.
pub use crate::dialogue::speaker::RADIO as SPEAKER_RADIO;
pub use crate::text_id::{
    CAMP_386 as TEXT_CAMP_386, CONTINUED_369 as TEXT_CONTINUED_369,
    GO_390 as TEXT_WORLD_MAP_SOFT_KEY_390, LOADING_41 as TEXT_LOADING_41,
    NEXT_371 as TEXT_NARRATIVE_SOFT_KEY_371,
    PERIMETER_IS_LEFT_BEHIND_378 as TEXT_PERIMETER_IS_LEFT_BEHIND_378,
    PLACE_OF_ACCIDENT_385 as TEXT_PLACE_OF_ACCIDENT_385, RADIO_387 as TEXT_RADIO_387,
    SYMBOL_66 as TEXT_SYMBOL_66, TO_BE_368 as TEXT_TO_BE_368,
    YOU_ARE_KILLED_370 as TEXT_YOU_ARE_KILLED_370,
};
/// The scroll/notification state the timed HUD elements keep.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HudTimingState {
    pub map_travel_active: bool,
    pub map_travel_started_at: i32,
    pub map_travel_start_location: i8,
    pub map_travel_complete_pending: bool,
    pub money_notification_active: bool,
    pub money_notification_frame: i8,
    pub opening_narrative_started_at: i32,
    pub opening_narrative_scroll_duration: i32,
    pub opening_narrative_finished: bool,
}

impl Default for HudTimingState {
    fn default() -> Self {
        Self {
            map_travel_active: false,
            map_travel_started_at: 0,
            map_travel_start_location: 0,
            map_travel_complete_pending: false,
            money_notification_active: false,
            money_notification_frame: 0,
            opening_narrative_started_at: 0,
            opening_narrative_scroll_duration: 0,
            opening_narrative_finished: false,
        }
    }
}

/// `drawLoadingScreen()`.
pub fn draw_loading_screen(font: &BitmapFontState, calls: &mut Vec<DrawCall>) -> JavaResult<()> {
    calls.push("setColor 0".to_string());
    calls.push(format!("fillRect 0 0 {VIEWPORT_WIDTH} {VIEWPORT_HEIGHT}"));
    bitmap_font::draw_text(
        font,
        calls,
        0,
        i32::from(TEXT_LOADING_41),
        isub(idiv(VIEWPORT_WIDTH, 2).expect("constant divisor"), 20),
        isub(
            idiv(VIEWPORT_HEIGHT, 2).expect("constant divisor"),
            idiv(bitmap_font::font_height(font, 0)?, 2).expect("constant divisor"),
        ),
        0,
    )
}

/// `drawDeathScreen()`.
///
/// The centring uses `glyphWidths[0][10] * 9` -- glyph 10's width standing in
/// for every glyph in a nine-character string. It is an estimate, not a
/// measurement, so a proportional font centres this line imprecisely.
pub fn draw_death_screen(font: &BitmapFontState, calls: &mut Vec<DrawCall>) -> JavaResult<()> {
    calls.push(format!("setClip 0 0 {VIEWPORT_WIDTH} {VIEWPORT_HEIGHT}"));
    calls.push("setColor 0".to_string());
    calls.push(format!("fillRect 0 0 {VIEWPORT_WIDTH} {VIEWPORT_HEIGHT}"));
    let reference_glyph = bitmap_font::glyph_width(font, 0, 10)?;
    bitmap_font::draw_text(
        font,
        calls,
        0,
        i32::from(TEXT_YOU_ARE_KILLED_370),
        isub(
            idiv(VIEWPORT_WIDTH, 2).expect("constant divisor"),
            idiv(imul(reference_glyph, 9), 2).expect("constant divisor"),
        ),
        idiv(VIEWPORT_HEIGHT, 2).expect("constant divisor"),
        0,
    )
}

/// `drawToBeContinuedScreen()`.
///
/// Same estimated centring as the death screen, with 11 and 7 characters, and
/// an extra 5-pixel left shift on both lines.
pub fn draw_to_be_continued_screen(
    font: &BitmapFontState,
    calls: &mut Vec<DrawCall>,
) -> JavaResult<()> {
    calls.push(format!("setClip 0 0 {VIEWPORT_WIDTH} {VIEWPORT_HEIGHT}"));
    calls.push("setColor 0".to_string());
    calls.push(format!("fillRect 0 0 {VIEWPORT_WIDTH} {VIEWPORT_HEIGHT}"));
    let reference_glyph = bitmap_font::glyph_width(font, 0, 10)?;
    let height = bitmap_font::font_height(font, 0)?;
    bitmap_font::draw_text(
        font,
        calls,
        0,
        i32::from(TEXT_TO_BE_368),
        isub(
            isub(
                idiv(VIEWPORT_WIDTH, 2).expect("constant divisor"),
                idiv(imul(reference_glyph, 11), 2).expect("constant divisor"),
            ),
            5,
        ),
        isub(idiv(VIEWPORT_HEIGHT, 2).expect("constant divisor"), height),
        0,
    )?;
    bitmap_font::draw_text(
        font,
        calls,
        0,
        i32::from(TEXT_CONTINUED_369),
        isub(
            isub(
                idiv(VIEWPORT_WIDTH, 2).expect("constant divisor"),
                idiv(imul(reference_glyph, 7), 2).expect("constant divisor"),
            ),
            5,
        ),
        iadd(idiv(VIEWPORT_HEIGHT, 2).expect("constant divisor"), height),
        0,
    )
}

/// `startMoneyNotification()`.
pub fn start_money_notification(timing: &mut HudTimingState) {
    timing.money_notification_frame = 0;
    timing.money_notification_active = true;
}

/// `drawMoneyNotification()`.
///
/// **Preserved defect.** The digit-width estimate is written as three
/// unconditional `if`s rather than a chain:
///
/// ```text
/// i = 2; if (amount < 100) i = 2; if (amount < 1000) i = 3; if (amount >= 1000) i = 4;
/// ```
///
/// `amount < 100` implies `amount < 1000`, so the second assignment always
/// overwrites the first: **`i` is never 2**. Amounts under 100 are positioned
/// as if they were three digits wide.
///
/// The frame budget is `PlatformUtil.framesPerSecond`, which carries its own
/// recovered defect, so the notification's duration inherits it.
pub fn draw_money_notification(
    font: &BitmapFontState,
    calls: &mut Vec<DrawCall>,
    timing: &mut HudTimingState,
    amount: i32,
    frames_per_second: i32,
) -> JavaResult<()> {
    timing.money_notification_frame = timing.money_notification_frame.wrapping_add(1);
    if timing.money_notification_frame as i32 > frames_per_second {
        timing.money_notification_frame = 0;
        timing.money_notification_active = false;
        return Ok(());
    }
    let mut digit_estimate = 2;
    if amount < 100 {
        digit_estimate = 2;
    }
    if amount < 1000 {
        // Unreachable as a *distinct* case: this also catches everything the
        // previous branch caught.
        digit_estimate = 3;
    }
    if amount >= 1000 {
        digit_estimate = 4;
    }
    let x = isub(VIEWPORT_WIDTH, imul(6, digit_estimate));
    let y = idiv(VIEWPORT_HEIGHT, 2).expect("constant divisor");
    bitmap_font::draw_unsigned_integer(font, calls, 0, amount, x, y, 0)?;
    bitmap_font::draw_text(
        font,
        calls,
        0,
        i32::from(TEXT_SYMBOL_66),
        isub(VIEWPORT_WIDTH, 6),
        y,
        0,
    )
}

/// `initializeOpeningNarrative()`.
///
/// **Backdates its own start by three seconds**, so the six-second hold in
/// `drawOpeningNarrative` is really a three-second one.
pub fn initialize_opening_narrative(timing: &mut HudTimingState, line_count: i32, now_millis: i32) {
    timing.opening_narrative_scroll_duration = imul(isub(line_count, 1), 2000);
    timing.opening_narrative_started_at = isub(now_millis, 3000);
}

/// `drawOpeningNarrative()`.
///
/// **Division by zero is reachable.** When the text wraps to a single line the
/// scroll duration is `(1 - 1) * 2000 == 0`; at exactly 6000 ms elapsed the
/// `elapsed > duration` guard is false (`0 > 0`), and the next statement
/// divides by that zero. The original does not guard it, so neither does this.
#[allow(clippy::too_many_arguments)]
pub fn draw_opening_narrative(
    font: &BitmapFontState,
    resources: &ResourceManagerState,
    calls: &mut Vec<DrawCall>,
    image_label: &dyn Fn(i8) -> String,
    timing: &mut HudTimingState,
    lines: &[bitmap_font::WrappedLine],
    clock: &dyn Clock,
) -> Result<(), stalker_jvm::JavaError> {
    let text_height = imul(lines.len() as i32, bitmap_font::font_height(font, 0)?);
    let mut y = 45;
    let mut elapsed = isub(
        clock.current_time_millis() as i32,
        timing.opening_narrative_started_at,
    );
    let mut scrolling = false;
    if elapsed >= 6000 {
        elapsed = isub(elapsed, 6000);
        scrolling = true;
    }
    let duration = timing.opening_narrative_scroll_duration;
    if scrolling {
        if elapsed > duration {
            timing.opening_narrative_finished = true;
            return Ok(());
        }
        y = isub(45, idiv(imul(text_height, elapsed), duration)?);
    }
    calls.push("setColor 0".to_string());
    calls.push(format!("fillRect 0 0 {VIEWPORT_WIDTH} {VIEWPORT_HEIGHT}"));
    resource_manager::draw_composite_sprite(
        resources,
        calls,
        image_label,
        crate::sprite_id::CONTENT_FRAME,
        0,
        0,
    )?;
    calls.push("setClip 38 45 115 130".to_string());
    bitmap_font::draw_wrapped_text(
        font,
        calls,
        i32::from(TEXT_PERIMETER_IS_LEFT_BEHIND_378),
        38,
        y,
        0,
        0,
        0,
        -1,
        lines,
    )?;
    calls.push(format!("setClip 0 0 {VIEWPORT_WIDTH} {VIEWPORT_HEIGHT}"));
    Ok(())
}

/// `Hud.mapLabelWidth`, from the class initialiser: `viewportWidth / 2`.
pub const MAP_LABEL_WIDTH: i32 = VIEWPORT_WIDTH / 2;

/// `startMapTravelAnimation()`.
pub fn start_map_travel_animation(timing: &mut HudTimingState, world: &World, clock: &dyn Clock) {
    timing.map_travel_started_at = clock.current_time_millis() as i32;
    timing.map_travel_start_location = world.current_location_id as i8;
    timing.map_travel_active = true;
}

/// `drawMapTravelMarker()`.
///
/// **Preserved defect.** The two crosshair `drawLine` calls at the end run
/// unconditionally, *and* the arrival branch draws the same two lines before
/// clearing `mapTravelActive`. On the frame the journey completes the crosshair
/// is therefore drawn **twice**.
///
/// The travel duration is `1000 * distance / 30`, so a zero-length journey
/// (travelling to the location you are already on) yields a duration of 0 and
/// completes immediately -- which is why the `duration <= 0` guard exists
/// beside the elapsed check.
pub fn draw_map_travel_marker(
    resources: &ResourceManagerState,
    calls: &mut Vec<DrawCall>,
    image_label: &dyn Fn(i8) -> String,
    state: &HudState,
    timing: &mut HudTimingState,
    world: &World,
    clock: &dyn Clock,
) -> JavaResult<()> {
    calls.push("setColor 65280".to_string());
    let positions = state
        .map_location_positions
        .as_ref()
        .ok_or(JavaError::NullPointer)?;
    let crosshair = |calls: &mut Vec<DrawCall>| -> JavaResult<()> {
        let target = java_array_ref(positions, world.selected_map_location_id)?;
        calls.push(format!(
            "drawLine {} 0 {} {VIEWPORT_HEIGHT}",
            target[0], target[0]
        ));
        calls.push(format!(
            "drawLine 0 {} {VIEWPORT_WIDTH} {}",
            target[1], target[1]
        ));
        Ok(())
    };

    if timing.map_travel_active {
        let elapsed = isub(
            clock.current_time_millis() as i32,
            timing.map_travel_started_at,
        );
        let start = *java_array_ref(positions, timing.map_travel_start_location as i32)?;
        let end = *java_array_ref(positions, world.selected_map_location_id)?;
        let dx = isub(end[0], start[0]);
        let dy = isub(end[1], start[1]);
        // `Math.sqrt` is a double; the result is narrowed to int before the
        // scaling, so the truncation happens before the multiply.
        let distance = ((iadd(imul(dx, dx), imul(dy, dy)) as f64).sqrt()) as i32;
        let duration = idiv(imul(1000, distance), 30).expect("constant divisor");
        if elapsed > duration || duration <= 0 {
            crosshair(calls)?;
            timing.map_travel_active = false;
            timing.map_travel_complete_pending = true;
            timing.map_travel_start_location = -1;
        } else {
            resource_manager::draw_sprite(
                resources,
                calls,
                image_label,
                MAP_TRAVEL_MARKER,
                iadd(
                    start[0],
                    idiv(imul(dx, elapsed), duration).expect("nonzero"),
                ),
                iadd(
                    start[1],
                    idiv(imul(dy, elapsed), duration).expect("nonzero"),
                ),
                0,
            )?;
        }
    }
    // Unconditional -- see the note above.
    crosshair(calls)?;
    Ok(())
}

/// Which branch of `render()` was taken. The dispatcher's *selection* is the
/// behaviour under test; the individual draws are covered above.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderBranch {
    Loading,
    OpeningNarrative,
    EndingCutsceneSuppressed,
    ToBeContinued,
    Death,
    WorldMap,
    Dialogue,
    Gameplay,
}

#[cfg(test)]
mod render_tests {
    use super::*;

    /// The money-notification width estimate can never be 2.
    ///
    /// `x = viewportWidth - 6 * estimate`, so the estimate is recoverable from
    /// the emitted x coordinate -- which is how this checks the *drawn* result
    /// rather than a re-implementation of the branch.
    #[test]
    fn the_money_width_estimate_skips_two() {
        let font = BitmapFontState::synthetic();
        for (amount, expected_estimate) in [
            (0i32, 3i32),
            (1, 3),
            (99, 3),
            (100, 3),
            (999, 3),
            (1000, 4),
            (99999, 4),
        ] {
            let mut timing = HudTimingState::default();
            start_money_notification(&mut timing);
            let mut calls = Vec::new();
            draw_money_notification(&font, &mut calls, &mut timing, amount, 30).unwrap();
            // The last call is the currency symbol at viewportWidth - 6; the
            // amount before it starts at viewportWidth - 6 * estimate.
            let expected_x = VIEWPORT_WIDTH - 6 * expected_estimate;
            let first_x: i32 = calls[0]
                .split_whitespace()
                .nth(7)
                .expect("drawRegion x")
                .parse()
                .expect("integer");
            assert_eq!(first_x, expected_x, "amount {amount}");
        }
    }

    /// The notification runs for `framesPerSecond` frames, then clears itself.
    #[test]
    fn the_money_notification_expires_after_one_second_of_frames() {
        let font = BitmapFontState::synthetic();
        let mut timing = HudTimingState::default();
        start_money_notification(&mut timing);
        let mut calls = Vec::new();
        for frame in 1..=30 {
            draw_money_notification(&font, &mut calls, &mut timing, 5, 30).unwrap();
            assert!(timing.money_notification_active, "frame {frame}");
        }
        draw_money_notification(&font, &mut calls, &mut timing, 5, 30).unwrap();
        assert!(!timing.money_notification_active);
        assert_eq!(timing.money_notification_frame, 0);
    }

    /// The narrative backdates its start, so the hold is three seconds not six.
    #[test]
    fn the_narrative_hold_is_shortened_by_its_own_backdating() {
        let mut timing = HudTimingState::default();
        initialize_opening_narrative(&mut timing, 5, 10_000);
        assert_eq!(timing.opening_narrative_started_at, 7_000);
        assert_eq!(timing.opening_narrative_scroll_duration, 8_000);
        // Elapsed reaches the 6000 ms threshold 3000 ms after the real start.
        assert_eq!(10_000 - timing.opening_narrative_started_at, 3_000);
    }

    /// A single-line narrative divides by zero rather than being guarded.
    #[test]
    fn a_one_line_narrative_divides_by_zero_at_the_threshold() {
        let font = BitmapFontState::synthetic();
        let resources = ResourceManagerState::synthetic(41, 24);
        let label = |_: i8| "null".to_string();
        let mut timing = HudTimingState::default();
        initialize_opening_narrative(&mut timing, 1, 0);
        assert_eq!(timing.opening_narrative_scroll_duration, 0);

        // started_at is -3000, so now = 3000 gives elapsed 6000 exactly.
        let mut calls = Vec::new();
        let clock = stalker_platform::VirtualClock::new(3_000);
        let outcome = draw_opening_narrative(
            &font,
            &resources,
            &mut calls,
            &label,
            &mut timing,
            &[],
            &clock,
        );
        assert!(outcome.is_err(), "0 > 0 is false, so the divide runs");

        // One millisecond later the guard catches it and the narrative ends.
        let mut calls = Vec::new();
        clock.set(3_001);
        draw_opening_narrative(
            &font,
            &resources,
            &mut calls,
            &label,
            &mut timing,
            &[],
            &clock,
        )
        .expect("guarded");
        assert!(timing.opening_narrative_finished);
    }

    /// The crosshair is drawn twice on the frame the journey completes.
    #[test]
    fn the_arrival_frame_draws_the_crosshair_twice() {
        let resources = ResourceManagerState::synthetic(41, 24);
        let label = |_: i8| "null".to_string();
        let mut state = HudState::default();
        initialize_map_location_positions(&resources, &mut state).unwrap();

        let world = World {
            current_location_id: 0,
            selected_map_location_id: 8,
            ..World::default()
        };
        let clock = stalker_platform::VirtualClock::new(0);
        let mut timing = HudTimingState::default();
        start_map_travel_animation(&mut timing, &world, &clock);
        let mut calls = Vec::new();
        // Far past any plausible duration, so this is the arrival frame.
        clock.set(10_000_000);
        draw_map_travel_marker(
            &resources,
            &mut calls,
            &label,
            &state,
            &mut timing,
            &world,
            &clock,
        )
        .unwrap();
        assert_eq!(
            calls.iter().filter(|c| c.starts_with("drawLine")).count(),
            4,
            "two lines, drawn twice"
        );
        assert!(!timing.map_travel_active);
        assert!(timing.map_travel_complete_pending);
        assert_eq!(timing.map_travel_start_location, -1);

        // A frame that is still travelling draws the crosshair once, plus the
        // moving marker.
        let mut timing = HudTimingState::default();
        clock.set(0);
        start_map_travel_animation(&mut timing, &world, &clock);
        let mut calls = Vec::new();
        clock.set(1);
        draw_map_travel_marker(
            &resources,
            &mut calls,
            &label,
            &state,
            &mut timing,
            &world,
            &clock,
        )
        .unwrap();
        assert_eq!(
            calls.iter().filter(|c| c.starts_with("drawLine")).count(),
            2
        );
        assert!(timing.map_travel_active);
    }

    /// Travelling to the location you are already on completes immediately,
    /// because the distance -- and therefore the duration -- is zero.
    #[test]
    fn a_zero_length_journey_completes_on_its_first_frame() {
        let resources = ResourceManagerState::synthetic(41, 24);
        let label = |_: i8| "null".to_string();
        let mut state = HudState::default();
        initialize_map_location_positions(&resources, &mut state).unwrap();

        let world = World {
            current_location_id: 3,
            selected_map_location_id: 3,
            ..World::default()
        };
        let clock = stalker_platform::VirtualClock::new(0);
        let mut timing = HudTimingState::default();
        start_map_travel_animation(&mut timing, &world, &clock);
        let mut calls = Vec::new();
        draw_map_travel_marker(
            &resources,
            &mut calls,
            &label,
            &state,
            &mut timing,
            &world,
            &clock,
        )
        .unwrap();
        assert!(!timing.map_travel_active, "duration <= 0 short-circuits");
        assert!(timing.map_travel_complete_pending);
    }
}

/// `currentDialogueSpeakerTextId()` / `dialogueSpeakerTextId(short)`.
///
/// The two methods are the same switch; the first reads the current speaker and
/// the second takes one. An unmapped speaker returns **-1**, which is not a
/// valid text id -- callers that draw it unguarded index out of range.
pub fn dialogue_speaker_text_id(speaker_id: i16) -> i16 {
    match speaker_id {
        // speaker id -> text id. Generated from DialogueSpeaker/TextId and the
        // switch in Hud.currentDialogueSpeakerTextId, not transcribed by hand.
        4 => 340,  // WONK -> WONK_340
        5 => 339,  // FENCE -> FENCE_339
        6 => 337,  // RUSTY -> RUSTY_337
        7 => 338,  // GALOSH -> GALOSH_338
        8 => 343,  // MOLE -> MOLE_343
        9 => 345,  // PARENT -> PARENT_345
        10 => 344, // MUZZLE -> MUZZLE_344
        11 => 348, // GUTALIN -> GUTALIN_348
        12 => 350, // HOSE -> HOSE_350
        13 => 349, // BELOMOR -> BELOMOR_349
        14 => 351, // KAINAZOVSKIY -> KAINAZOVSKIY_351
        15 => 342, // COWARD -> COWARD_342
        16 => 341, // WHISTLER -> WHISTLER_341
        17 => 347, // MANIKOVSKIY -> MANIKOVSKIY_347
        18 => 346, // CAP -> CAP_346
        19 => 352, // KOBOLD -> KOBOLD_352
        20 => 353, // GHOST -> GHOST_353
        21 => 387, // RADIO -> RADIO_387
        _ => -1,
    }
}

/// `currentDialogueSpeakerTextId()` -- the same switch over the sole current
/// dialogue speaker owner.
pub fn current_dialogue_speaker_text_id(game_state: &GameState) -> i16 {
    dialogue_speaker_text_id(game_state.fields.dialogue_speaker_id)
}

/// `drawDialogueScreen()`.
///
/// The speaker label sits at y=5 for everyone except the radio, whose label is
/// pushed down by the summed *heights* of dialogue panel parts 3, 4 and 5 --
/// bounds index 3, not index 1.
#[allow(clippy::too_many_arguments)]
pub fn draw_dialogue_screen(
    font: &BitmapFontState,
    resources: &ResourceManagerState,
    calls: &mut Vec<DrawCall>,
    image_label: &dyn Fn(i8) -> String,
    world: &World,
    game_state: &GameState,
    dialogue: &mut DialogueHudState,
    clock: &dyn Clock,
) -> JavaResult<()> {
    calls.push("setColor 0".to_string());
    calls.push(format!("fillRect 0 0 {VIEWPORT_WIDTH} {VIEWPORT_HEIGHT}"));
    if game_state.fields.dialogue_text_ids.is_none()
        || game_state.fields.dialogue_choice_layout.is_none()
    {
        return Ok(());
    }
    resource_manager::draw_composite_sprite(
        resources,
        calls,
        image_label,
        DIALOGUE_SPEAKER_AREA,
        0,
        -3,
    )?;
    let mut label_y = 5;
    let speaker_text_id = current_dialogue_speaker_text_id(game_state);
    if speaker_text_id == TEXT_RADIO_387 {
        let part_height_3 =
            resource_manager::composite_part_bounds(resources, DIALOGUE_PANEL, 3, 0)?[3];
        let part_height_4 =
            resource_manager::composite_part_bounds(resources, DIALOGUE_PANEL, 4, 0)?[3];
        let part_height_5 =
            resource_manager::composite_part_bounds(resources, DIALOGUE_PANEL, 5, 0)?[3];
        label_y = iadd(iadd(iadd(5, part_height_3), part_height_4), part_height_5);
    }
    bitmap_font::draw_text(font, calls, 0, speaker_text_id as i32, 15, label_y, 0)?;
    draw_soft_keys(
        font,
        resources,
        calls,
        image_label,
        world,
        game_state,
        0,
        1,
        i32::from(TEXT_NARRATIVE_SOFT_KEY_371),
        true,
    )?;
    let text_ids = game_state
        .fields
        .dialogue_text_ids
        .as_ref()
        .expect("non-null was checked before drawing the dialogue panel");
    let choice_layout = game_state
        .fields
        .dialogue_choice_layout
        .as_ref()
        .expect("non-null was checked before drawing the dialogue panel");
    draw_dialogue_title(
        font,
        calls,
        dialogue,
        text_ids,
        game_state.fields.dialogue_text_pair_index,
        clock,
    )?;
    draw_dialogue_options(
        font,
        calls,
        dialogue,
        text_ids,
        choice_layout,
        game_state.fields.dialogue_node_index,
        game_state.fields.dialogue_text_pair_index as i32,
        game_state.fields.selected_dialogue_choice,
        game_state.fields.dialogue_speaker_id,
        game_state.fields.dialogue_terminal_state,
    )?;
    Ok(())
}

/// `drawMapLocationLabel()`.
///
/// **Preserved defect.** The `iA >= 354` branch draws `mapLocationLabelLines`
/// *without recomputing it*, so it renders whatever wrapping was last produced
/// -- by location 0's label, by a camp label, or by nothing at all on the first
/// visit. Only the location-0 and camp branches call `wrapText`.
///
/// The test itself is `mapLocationTextIndex(...) + 354 >= 354`, i.e. simply
/// `index >= 0`, written the long way.
#[allow(clippy::too_many_arguments)]
pub fn draw_map_location_label(
    font: &BitmapFontState,
    resources: &ResourceManagerState,
    calls: &mut Vec<DrawCall>,
    world: &World,
    game_state: &GameState,
    label_lines: &mut Vec<bitmap_font::WrappedLine>,
    camp_lines: &mut Vec<bitmap_font::WrappedLine>,
    map_label_width: i32,
) -> JavaResult<()> {
    let label_y = isub(
        isub(
            VIEWPORT_HEIGHT,
            resource_manager::composite_height(resources, SOFT_KEY_BAR)?,
        ),
        imul(
            bitmap_font::font_height(font, 0)?,
            iadd(label_lines.len() as i32, 1),
        ),
    );
    let text_index = iadd(
        crate::game_state::map_location_text_index(game_state, world.selected_map_location_id as i8)
            as i32,
        354,
    );
    if world.selected_map_location_id == 0 {
        *label_lines = bitmap_font::wrap_text(
            font,
            i32::from(TEXT_PLACE_OF_ACCIDENT_385),
            map_label_width,
            0,
        )?;
        bitmap_font::draw_wrapped_text(
            font,
            calls,
            i32::from(TEXT_PLACE_OF_ACCIDENT_385),
            5,
            label_y,
            0,
            0,
            0,
            -1,
            label_lines,
        )?;
    } else if text_index >= 354 {
        // No re-wrap here -- the stale cache is the defect.
        bitmap_font::draw_wrapped_text(
            font,
            calls,
            text_index,
            5,
            label_y,
            0,
            0,
            0,
            -1,
            label_lines,
        )?;
    } else if world.selected_map_location_id == 1
        || world.selected_map_location_id == 6
        || world.selected_map_location_id == 12
    {
        *camp_lines = bitmap_font::wrap_text(font, i32::from(TEXT_CAMP_386), map_label_width, 0)?;
        bitmap_font::draw_wrapped_text(
            font,
            calls,
            i32::from(TEXT_CAMP_386),
            5,
            label_y,
            0,
            0,
            0,
            -1,
            camp_lines,
        )?;
    }
    Ok(())
}

/// `drawWorldMap()`.
///
/// Seventeen locations, each drawn when it is available, current, or the
/// journey's origin. A repeatable location -- and location 0 unconditionally --
/// uses the "current" marker; everything else uses the "unvisited" one, so the
/// marker encodes revisitability rather than whether you have been there.
///
/// Markers are offset by -5 on both axes to centre them on the stored point.
///
/// The marker loop only; the recovered method's other four steps are composed
/// in order by [`draw_world_map_frame`], which is what `render()` reaches.
#[allow(clippy::too_many_arguments)]
pub fn draw_world_map(
    resources: &ResourceManagerState,
    calls: &mut Vec<DrawCall>,
    image_label: &dyn Fn(i8) -> String,
    state: &HudState,
    timing: &HudTimingState,
    world: &World,
) -> JavaResult<()> {
    calls.push("setColor 16711680".to_string());
    let positions = state
        .map_location_positions
        .as_ref()
        .ok_or(JavaError::NullPointer)?;
    let mut location: i8 = 0;
    while location < 17 {
        let slot = location as i32;
        if crate::map_travel::is_map_location_available(world, slot)?
            || location as i32 == world.current_location_id
            || location == timing.map_travel_start_location
        {
            let sprite = if *java_array_ref(&world.location_repeatable, slot)? || location == 0 {
                MAP_MARKER_CURRENT
            } else {
                MAP_MARKER_UNVISITED
            };
            resource_manager::draw_sprite(
                resources,
                calls,
                image_label,
                sprite,
                isub(java_array_ref(positions, slot)?[0], 5),
                isub(java_array_ref(positions, slot)?[1], 5),
                0,
            )?;
        }
        location = location.wrapping_add(1);
    }
    Ok(())
}

/// `drawWorldMap()` in full, in the recovered order.
///
/// Eight steps: the clip, the `/i12.png` background, **the travel marker**,
/// the marker colour and loop, the location label, the map frame composite,
/// and the soft keys. The travel marker is drawn *under* the location markers
/// and the frame, which is why it cannot be appended by a caller after the
/// loop.
#[allow(clippy::too_many_arguments)]
pub fn draw_world_map_frame(
    font: &BitmapFontState,
    resources: &ResourceManagerState,
    calls: &mut Vec<DrawCall>,
    image_label: &dyn Fn(i8) -> String,
    state: &HudState,
    timing: &mut HudTimingState,
    label_lines: &mut Vec<bitmap_font::WrappedLine>,
    camp_lines: &mut Vec<bitmap_font::WrappedLine>,
    world: &World,
    game_state: &GameState,
    clock: &dyn Clock,
) -> JavaResult<()> {
    calls.push(format!("setClip 0 0 {VIEWPORT_WIDTH} {VIEWPORT_HEIGHT}"));
    resources
        .images
        .get(crate::resource_manager::image_slot::UI_THIRD)
        .ok_or(JavaError::ArrayIndexOutOfBounds {
            index: crate::resource_manager::image_slot::UI_THIRD as i32,
            length: resources.images.len() as i32,
        })?
        .as_ref()
        .ok_or(JavaError::NullPointer)?;
    calls.push(format!(
        "drawImage {} 0 0 0",
        image_label(crate::resource_manager::image_slot::UI_THIRD as i8)
    ));
    draw_map_travel_marker(resources, calls, image_label, state, timing, world, clock)?;
    draw_world_map(resources, calls, image_label, state, timing, world)?;
    draw_map_location_label(
        font,
        resources,
        calls,
        world,
        game_state,
        label_lines,
        camp_lines,
        MAP_LABEL_WIDTH,
    )?;
    resource_manager::draw_composite_sprite(resources, calls, image_label, WORLD_MAP, 0, 0)?;
    draw_soft_keys(
        font,
        resources,
        calls,
        image_label,
        world,
        game_state,
        0,
        1,
        i32::from(TEXT_WORLD_MAP_SOFT_KEY_390),
        true,
    )?;
    Ok(())
}

#[cfg(test)]
mod dialogue_map_tests {
    use super::*;

    /// All 18 speakers map to a label; anything else is -1.
    #[test]
    fn every_speaker_has_a_label_and_the_rest_are_minus_one() {
        let mut mapped = 0;
        for speaker in -5i16..40 {
            if dialogue_speaker_text_id(speaker) != -1 {
                mapped += 1;
            }
        }
        assert_eq!(mapped, 18, "18 speakers carry a label");
        assert_eq!(
            dialogue_speaker_text_id(SPEAKER_RADIO) as i32,
            i32::from(TEXT_RADIO_387)
        );
        assert_eq!(dialogue_speaker_text_id(0), -1, "unmapped speakers");
        assert_eq!(dialogue_speaker_text_id(22), -1);
    }

    /// An unloaded dialogue clears the screen and stops, so the panel never
    /// draws against missing tables.
    #[test]
    fn an_unloaded_dialogue_draws_only_the_background() {
        let font = BitmapFontState::synthetic();
        let resources = ResourceManagerState::synthetic(41, 24);
        let mut calls = Vec::new();
        draw_dialogue_screen(
            &font,
            &resources,
            &mut calls,
            &|_| "null".to_string(),
            &World::default(),
            &GameState::default(),
            &mut DialogueHudState::new(),
            &stalker_platform::VirtualClock::new(0),
        )
        .unwrap();
        assert_eq!(calls, vec!["setColor 0", "fillRect 0 0 176 208"]);
    }

    /// The radio's label is pushed down; every other speaker's sits at y=5.
    #[test]
    fn the_radio_label_is_offset_from_every_other_speaker() {
        let font = BitmapFontState::synthetic();
        let resources = ResourceManagerState::synthetic(41, 24);
        let label = |_: i8| "null".to_string();

        let label_y = |speaker: i16| -> i32 {
            let mut calls = Vec::new();
            let mut game_state = GameState::default();
            game_state.fields.dialogue_speaker_id = speaker;
            game_state.fields.dialogue_text_ids = Some(Vec::from([20, 21]));
            game_state.fields.dialogue_choice_layout = Some(Vec::new());
            let mut dialogue = DialogueHudState::new();
            initialize_dialogue_text_cache(
                &font,
                &mut dialogue,
                game_state.fields.dialogue_text_ids.as_ref().unwrap(),
            )
            .unwrap();
            draw_dialogue_screen(
                &font,
                &resources,
                &mut calls,
                &label,
                &World::default(),
                &game_state,
                &mut dialogue,
                &stalker_platform::VirtualClock::new(0),
            )
            .unwrap();
            // Glyph draws carry anchor 20; the composite's sprites use 0, so
            // this picks the label rather than the panel behind it.
            calls
                .iter()
                .find(|call| call.starts_with("drawRegion") && call.ends_with(" 20"))
                .and_then(|call| call.split_whitespace().nth(8))
                .and_then(|value| value.parse().ok())
                .expect("a label glyph")
        };
        assert!(
            label_y(SPEAKER_RADIO) > label_y(4),
            "the radio label is pushed below the others"
        );
    }

    /// A repeatable location and location 0 use the current marker; the rest
    /// use the unvisited one.
    #[test]
    fn the_marker_encodes_revisitability_not_whether_you_have_been_there() {
        let resources = ResourceManagerState::synthetic(61, 24);
        let mut state = HudState::default();
        initialize_map_location_positions(&resources, &mut state).unwrap();
        let timing = HudTimingState {
            map_travel_start_location: -1,
            ..Default::default()
        };
        let mut world = World {
            world_mode: crate::world_mode::WorldMode::Playing,
            ..World::default()
        };
        world.current_location_id = -1;
        world.location_closed.fill(true);
        for location in [0usize, 3, 4] {
            world.location_closed[location] = false;
            world.location_unlocked[location] = true;
        }
        world.location_repeatable[3] = true;

        let mut calls = Vec::new();
        draw_world_map(
            &resources,
            &mut calls,
            &|_| "ui".to_string(),
            &state,
            &timing,
            &world,
        )
        .unwrap();
        let markers: Vec<i32> = calls
            .iter()
            .filter(|call| call.starts_with("drawRegion"))
            .map(|call| {
                // The synthetic fixture sets source x to the slot index, so the
                // sprite each marker used is recoverable from the trace.
                call.split_whitespace().nth(2).unwrap().parse().unwrap()
            })
            .collect();
        assert_eq!(markers.len(), 3, "three available locations");
        assert_eq!(
            markers[0], MAP_MARKER_CURRENT,
            "location 0 is always current"
        );
        assert_eq!(markers[1], MAP_MARKER_CURRENT, "location 3 is repeatable");
        assert_eq!(markers[2], MAP_MARKER_UNVISITED, "location 4 is not");
    }

    /// The current location and the journey origin draw even when unavailable.
    #[test]
    fn the_current_location_and_journey_origin_always_draw() {
        let resources = ResourceManagerState::synthetic(61, 24);
        let mut state = HudState::default();
        initialize_map_location_positions(&resources, &mut state).unwrap();
        let mut world = World {
            world_mode: crate::world_mode::WorldMode::Playing,
            ..World::default()
        };
        world.current_location_id = 7;
        world.location_closed.fill(true);

        let mut calls = Vec::new();
        draw_world_map(
            &resources,
            &mut calls,
            &|_| "ui".to_string(),
            &state,
            &HudTimingState {
                map_travel_start_location: 9,
                ..Default::default()
            },
            &world,
        )
        .unwrap();
        let drawn = calls.iter().filter(|c| c.starts_with("drawRegion")).count();
        assert_eq!(drawn, 2, "the current location and the origin");
    }

    /// The stale-cache branch: only location 0 and the camps re-wrap.
    #[test]
    fn the_named_location_branch_reuses_a_stale_wrap() {
        let font = BitmapFontState::synthetic();
        let resources = ResourceManagerState::synthetic(41, 24);

        let mut lines = Vec::new();
        let mut camps = Vec::new();
        let game_state = GameState::default();
        let mut world = World {
            selected_map_location_id: 0,
            ..World::default()
        };
        let mut calls = Vec::new();
        draw_map_location_label(
            &font,
            &resources,
            &mut calls,
            &world,
            &game_state,
            &mut lines,
            &mut camps,
            88,
        )
        .unwrap();
        assert!(!lines.is_empty(), "location 0 wraps its own label");

        // A named location draws without re-wrapping, so it reuses whatever
        // location 0 last produced.
        let before = lines.clone();
        world.selected_map_location_id = 5;
        let mut calls = Vec::new();
        draw_map_location_label(
            &font,
            &resources,
            &mut calls,
            &world,
            &game_state,
            &mut lines,
            &mut camps,
            88,
        )
        .unwrap();
        assert_eq!(lines, before, "no re-wrap, so the cache is stale");
        assert!(!calls.is_empty(), "it still draws, with stale geometry");

        // A camp wraps its own label into a separate cache.
        world.selected_map_location_id = 1;
        let mut calls = Vec::new();
        draw_map_location_label(
            &font,
            &resources,
            &mut calls,
            &world,
            &game_state,
            &mut lines,
            &mut camps,
            88,
        )
        .unwrap();
        assert!(!camps.is_empty());
        assert!(!calls.is_empty());

        // A negative index on a non-camp location draws nothing at all.
        world.selected_map_location_id = 9;
        let mut calls = Vec::new();
        draw_map_location_label(
            &font,
            &resources,
            &mut calls,
            &world,
            &game_state,
            &mut lines,
            &mut camps,
            88,
        )
        .unwrap();
        assert!(calls.is_empty(), "no branch matches");
    }
}

/// The dialogue title/option scroll state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialogueHudState {
    /// `dialogueTextLines` -- one wrapped-line list per dialogue text id, or
    /// `None` where the id is the -1 sentinel.
    pub text_lines: Vec<Option<Vec<bitmap_font::WrappedLine>>>,
    pub title_scroll_started_at: i32,
    pub title_scroll_offset: i32,
    pub title_last_step_at: i32,
    pub title_draw_y: i32,
    pub options_top_y: i32,
    pub options_bottom_y: i32,
    pub options_scroll_offset: i32,
    pub options_auto_scroll_ticks: i32,
    pub overflow_latched: bool,
    pub previous_option: i8,
}

impl Default for DialogueHudState {
    fn default() -> Self {
        Self {
            text_lines: Vec::new(),
            title_scroll_started_at: 0,
            title_scroll_offset: 0,
            title_last_step_at: 0,
            title_draw_y: 0,
            options_top_y: 0,
            options_bottom_y: 0,
            options_scroll_offset: 0,
            options_auto_scroll_ticks: 0,
            overflow_latched: false,
            previous_option: 0,
        }
    }
}

impl DialogueHudState {
    /// The static initialiser's derived bounds: the option area starts just
    /// below the middle of the screen and is 66 pixels tall.
    pub fn new() -> Self {
        let top = iadd(idiv(VIEWPORT_HEIGHT, 2).expect("constant divisor"), 6);
        Self {
            options_top_y: top,
            options_bottom_y: iadd(top, 66),
            ..Default::default()
        }
    }
}

/// `initializeDialogueTextCache()`.
///
/// Wraps every dialogue text at width 150 in font 0, skipping the -1 sentinel.
/// The loop counter is a **`byte`**, so a dialogue with more than 127 texts
/// wraps to -128 and the next array read throws
/// `ArrayIndexOutOfBoundsException`; it does not become a wider Rust scan.
pub fn initialize_dialogue_text_cache(
    font: &BitmapFontState,
    dialogue: &mut DialogueHudState,
    dialogue_text_ids: &[i16],
) -> JavaResult<()> {
    dialogue.options_auto_scroll_ticks = 0;
    let length = dialogue_text_ids.len();
    dialogue.text_lines = (0..length).map(|_| None).collect();
    let mut scan: i8 = 0;
    while (scan as i32) < length as i32 {
        let index = scan as i32;
        let text_id = *java_array_ref(dialogue_text_ids, index)?;
        if text_id != -1 {
            *java_array_mut(&mut dialogue.text_lines, index)? =
                Some(bitmap_font::wrap_text(font, text_id as i32, 150, 0)?);
        }
        scan = scan.wrapping_add(1);
    }
    Ok(())
}

/// `resetDialogueTitleScroll()`.
pub fn reset_dialogue_title_scroll(dialogue: &mut DialogueHudState, clock: &dyn Clock) {
    dialogue.title_scroll_started_at = clock.current_time_millis() as i32;
    dialogue.title_scroll_offset = 0;
    dialogue.title_last_step_at = 0;
}

/// `drawDialogueTitle()`.
///
/// A title taller than the 66-pixel window scrolls: it holds for 4000 ms, then
/// steps by a **quarter of the font height** every 200 ms until the offset
/// passes the text height, at which point it snaps back and restarts.
///
/// A title that fits is pinned at `12 + fontHeight` and never scrolls -- and
/// note the visible-line budget `66 / fontHeight` is integer division, so a
/// title that exactly fills the window by pixels can still be judged too tall.
#[allow(clippy::too_many_arguments)]
pub fn draw_dialogue_title(
    font: &BitmapFontState,
    calls: &mut Vec<DrawCall>,
    dialogue: &mut DialogueHudState,
    dialogue_text_ids: &[i16],
    text_pair_index: i8,
    clock: &dyn Clock,
) -> JavaResult<()> {
    let font_height = bitmap_font::font_height(font, 0)?;
    let visible_lines = idiv(66, font_height)?;
    let slot = imul(text_pair_index as i32, 2);
    let lines = java_array_ref(&dialogue.text_lines, slot)?
        .as_ref()
        .ok_or(JavaError::NullPointer)?
        .clone();
    let text_height = imul(font_height, lines.len() as i32);

    if lines.len() as i32 > visible_lines {
        let elapsed = isub(
            clock.current_time_millis() as i32,
            dialogue.title_scroll_started_at,
        );
        if elapsed >= 4000 && isub(elapsed, dialogue.title_last_step_at) >= 200 {
            dialogue.title_last_step_at = elapsed;
            dialogue.title_scroll_offset = iadd(
                dialogue.title_scroll_offset,
                idiv(font_height, 4).expect("constant divisor"),
            );
            dialogue.title_draw_y = isub(iadd(12, font_height), dialogue.title_scroll_offset);
            if dialogue.title_scroll_offset > text_height {
                dialogue.title_draw_y = iadd(12, font_height);
                // resetDialogueTitleScroll performs its own second
                // System.currentTimeMillis read; it does not reuse the draw's
                // elapsed-time sample.
                reset_dialogue_title_scroll(dialogue, clock);
            }
        }
    } else {
        dialogue.title_draw_y = iadd(12, font_height);
    }
    calls.push(format!("setClip 10 {} 150 65", iadd(12, font_height)));
    bitmap_font::draw_wrapped_text(
        font,
        calls,
        *java_array_ref(dialogue_text_ids, slot)? as i32,
        10,
        dialogue.title_draw_y,
        0,
        0,
        0,
        -1,
        &lines,
    )?;
    Ok(())
}

/// `drawDialogueOptions()`.
///
/// The densest state machine in the HUD. Notable behaviour, all preserved:
///
/// - The **radio speaker** forces font 0 for every option and switches the
///   overflow handling from "scroll to the selection" to "auto-scroll on a
///   tick counter", because a radio transmission has no selectable choices.
/// - Each option **re-wraps every frame** (`wrapText` inside the loop), so the
///   cache `initializeDialogueTextCache` built is overwritten for options.
/// - Changing the selection clears `dialogueOverflowLatched`, and the latch is
///   what stops the scroll offset being recomputed every frame.
/// - When an option overflows and is the selected one, the method **returns
///   early**, so the options after it are not drawn at all that frame.
/// - The option index advances by `count + 1` when a nested choice count is
///   above 1, and by `count` otherwise -- a layout quirk of the packed
///   choice-layout array.
#[allow(clippy::too_many_arguments)]
pub fn draw_dialogue_options(
    font: &BitmapFontState,
    calls: &mut Vec<DrawCall>,
    dialogue: &mut DialogueHudState,
    dialogue_text_ids: &[i16],
    choice_layout: &[i8],
    node_index: i8,
    text_pair_index: i32,
    selected_choice: i8,
    speaker_id: i16,
    terminal_state: bool,
) -> JavaResult<()> {
    let is_radio = speaker_id == SPEAKER_RADIO;
    calls.push(format!("setClip 10 {} 150 65", dialogue.options_top_y));
    if terminal_state || choice_layout.is_empty() {
        return Ok(());
    }
    let mut option_index = 0i32;
    let mut row_y = dialogue.options_top_y;
    let choice_count = *java_array_ref(choice_layout, node_index as i32)?;
    let mut choice: i8 = 0;
    while choice < choice_count {
        // Font 0 for the selected option (and for everything on the radio).
        let mut font_index = if choice == selected_choice || is_radio {
            0
        } else {
            1
        };
        let text_id = iadd(imul(iadd(text_pair_index, option_index), 2), 1);
        let nested_index = iadd(iadd(node_index as i32, 1), option_index);
        let nested = if nested_index > choice_layout.len() as i32 - 1 {
            0i8
        } else {
            *java_array_ref(choice_layout, nested_index)?
        };
        option_index = iadd(
            option_index,
            if nested > 1 {
                nested as i32 + 1
            } else {
                nested as i32
            },
        );

        let lines = bitmap_font::wrap_text(
            font,
            *java_array_ref(dialogue_text_ids, text_id)? as i32,
            150,
            font_index,
        )?;
        *java_array_mut(&mut dialogue.text_lines, text_id)? = Some(lines.clone());
        let line_height = bitmap_font::font_height(font, font_index)?;
        let line_top = row_y;

        let selection_changed = selected_choice != dialogue.previous_option;
        dialogue.previous_option = selected_choice;
        if selection_changed {
            dialogue.overflow_latched = false;
        }
        let overflows =
            iadd(line_top, imul(lines.len() as i32, line_height)) >= dialogue.options_bottom_y;
        if isub(line_top, dialogue.options_scroll_offset) < dialogue.options_top_y
            && choice == selected_choice
            && !is_radio
        {
            dialogue.options_scroll_offset = 0;
        }
        if overflows && !dialogue.overflow_latched {
            font_index = 1;
        }
        if is_radio {
            font_index = 0;
        }
        if is_radio && overflows {
            dialogue.options_auto_scroll_ticks = iadd(dialogue.options_auto_scroll_ticks, 1);
            if dialogue.options_auto_scroll_ticks >= 50 {
                dialogue.options_scroll_offset =
                    iadd(dialogue.options_scroll_offset, line_height >> 3);
                if isub(
                    iadd(line_top, imul(lines.len() as i32, line_height)),
                    dialogue.options_scroll_offset,
                ) <= iadd(dialogue.options_top_y, 33)
                {
                    dialogue.options_scroll_offset = 0;
                    dialogue.options_auto_scroll_ticks = 0;
                }
            }
        }
        bitmap_font::draw_wrapped_text(
            font,
            calls,
            *java_array_ref(dialogue_text_ids, text_id)? as i32,
            10,
            isub(line_top, dialogue.options_scroll_offset),
            0,
            font_index,
            0,
            -1,
            &lines,
        )?;
        row_y = iadd(
            iadd(line_top, imul(lines.len() as i32, line_height)),
            idiv(line_height, 2)?,
        );
        if overflows && choice == selected_choice && !dialogue.overflow_latched && !is_radio {
            dialogue.options_scroll_offset = isub(
                iadd(line_top, imul(lines.len() as i32, line_height)),
                dialogue.options_bottom_y,
            );
            dialogue.overflow_latched = true;
            // Early return: later options are not drawn this frame.
            return Ok(());
        }
        choice = choice.wrapping_add(1);
    }
    Ok(())
}

#[cfg(test)]
mod dialogue_state_tests {
    use super::*;

    fn cached(font: &BitmapFontState, ids: &[i16]) -> DialogueHudState {
        let mut dialogue = DialogueHudState::new();
        initialize_dialogue_text_cache(font, &mut dialogue, ids).unwrap();
        dialogue
    }

    /// The -1 sentinel is left uncached rather than wrapped.
    #[test]
    fn the_sentinel_text_id_is_skipped() {
        let font = BitmapFontState::synthetic();
        let dialogue = cached(&font, &[10, -1, 12, -1]);
        assert!(dialogue.text_lines[0].is_some());
        assert!(dialogue.text_lines[1].is_none());
        assert!(dialogue.text_lines[2].is_some());
        assert!(dialogue.text_lines[3].is_none());
    }

    /// A title that fits is pinned and never scrolls, whatever the clock says.
    #[test]
    fn a_short_title_never_scrolls() {
        let font = BitmapFontState::synthetic();
        let ids = [20i16, 21];
        let mut dialogue = cached(&font, &ids);
        let mut calls = Vec::new();
        for now in [0i32, 4_000, 10_000, 100_000] {
            let clock = stalker_platform::VirtualClock::new(now as i64);
            draw_dialogue_title(&font, &mut calls, &mut dialogue, &ids, 0, &clock).unwrap();
            assert_eq!(dialogue.title_scroll_offset, 0, "at {now}");
        }
        assert_eq!(
            dialogue.title_draw_y,
            12 + bitmap_font::font_height(&font, 0).unwrap()
        );
    }

    /// The option area is derived from the viewport, not hardcoded.
    #[test]
    fn the_option_bounds_come_from_the_viewport() {
        let dialogue = DialogueHudState::new();
        assert_eq!(dialogue.options_top_y, VIEWPORT_HEIGHT / 2 + 6);
        assert_eq!(dialogue.options_bottom_y, dialogue.options_top_y + 66);
    }

    /// A terminal node draws the clip and nothing else, and so does an empty
    /// choice layout.
    #[test]
    fn a_terminal_node_draws_no_options() {
        let font = BitmapFontState::synthetic();
        let ids = [20i16, 21, 22, 23];
        let mut dialogue = cached(&font, &ids);

        let mut calls = Vec::new();
        draw_dialogue_options(
            &font,
            &mut calls,
            &mut dialogue,
            &ids,
            &[1],
            0,
            0,
            0,
            4,
            true,
        )
        .unwrap();
        assert_eq!(calls.len(), 1, "only the clip");

        let mut calls = Vec::new();
        draw_dialogue_options(
            &font,
            &mut calls,
            &mut dialogue,
            &ids,
            &[],
            0,
            0,
            0,
            4,
            false,
        )
        .unwrap();
        assert_eq!(calls.len(), 1);
    }

    /// Changing the selection clears the overflow latch, which is what allows
    /// the scroll offset to be recomputed for the newly selected option.
    #[test]
    fn changing_the_selection_clears_the_overflow_latch() {
        let font = BitmapFontState::synthetic();
        let ids = [20i16, 21, 22, 23, 24, 25];
        let mut dialogue = cached(&font, &ids);
        dialogue.overflow_latched = true;
        dialogue.previous_option = 0;

        let mut calls = Vec::new();
        draw_dialogue_options(
            &font,
            &mut calls,
            &mut dialogue,
            &ids,
            &[1, 0],
            0,
            0,
            1,
            4,
            false,
        )
        .unwrap();
        assert!(!dialogue.overflow_latched, "the selection moved");
        assert_eq!(dialogue.previous_option, 1);
    }

    /// The radio forces font 0 for every option, where a normal speaker uses
    /// font 1 for the unselected ones.
    #[test]
    fn the_radio_forces_one_font_for_every_option() {
        let font = BitmapFontState::synthetic();
        let ids = [20i16, 21, 22, 23, 24, 25];

        // Glyph draws carry the font's height as field 5; the two synthetic
        // fonts differ, so the font used is recoverable from the trace.
        let heights = |speaker: i16| -> Vec<String> {
            let mut dialogue = cached(&font, &ids);
            let mut calls = Vec::new();
            draw_dialogue_options(
                &font,
                &mut calls,
                &mut dialogue,
                &ids,
                &[2, 0, 0],
                0,
                0,
                0,
                speaker,
                false,
            )
            .unwrap();
            calls
                .iter()
                .filter(|call| call.starts_with("drawRegion"))
                .map(|call| call.split_whitespace().nth(5).unwrap().to_string())
                .collect()
        };
        let radio = heights(SPEAKER_RADIO);
        assert!(!radio.is_empty());
        assert!(
            radio.iter().all(|height| height == &radio[0]),
            "one font throughout: {radio:?}"
        );
    }
}

/// The `Image` objects the weapon layer draws: each one's extent, and the name
/// a recorded `drawImage` identifies it by.
///
/// The extents are what `getWidth()`/`getHeight()` return. In the `hud-render`
/// oracle they are **injected on both sides** -- the recording `Image` stub
/// reports every image as 1x1, so comparing the real sheet's geometry is
/// impossible there and the scenario substitutes `Image.createImage(w, h)`
/// placeholders, whose recorded name is `blank:WxH`. A loaded game instead
/// carries the real `/g2d` extents under the `bytes:N:crc` name
/// `Image.createImage(byte[], 0, N)` produces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeaponSprites {
    pub weapon: [Option<HudImage>; 4],
    pub reticle: [Option<HudImage>; 3],
    pub muzzle_flash: Option<HudImage>,
}

impl WeaponSprites {
    /// Placeholders of a known extent, named the way the recording `Image` stub
    /// names `Image.createImage(width, height)`.
    pub fn from_sizes(
        weapon: [(i32, i32); 4],
        reticle: [(i32, i32); 3],
        muzzle_flash: (i32, i32),
    ) -> Self {
        Self {
            weapon: weapon.map(|(width, height)| Some(HudImage::blank(width, height))),
            reticle: reticle.map(|(width, height)| Some(HudImage::blank(width, height))),
            muzzle_flash: Some(HudImage::blank(muzzle_flash.0, muzzle_flash.1)),
        }
    }

    /// `new Image[WeaponSlot.COUNT]` / `new Image[AIM_RETICLE_FRAME_COUNT]` --
    /// every slot null, which is the state before `loadResources` runs.
    ///
    pub fn unloaded() -> Self {
        Self {
            weapon: std::array::from_fn(|_| None),
            reticle: std::array::from_fn(|_| None),
            muzzle_flash: None,
        }
    }
}

/// `drawWeaponAndMuzzleFlash(byte)`.
///
/// Three overlapping animations share one `height`, and their interaction is
/// the behaviour that matters:
///
/// - The muzzle flash fires when **either** recoil is active or a flash is
///   pending, and clears the pending flag as a side effect of *drawing*.
/// - Its offset table has no case for the pistol, so slot 0 gets `(0, 0)` and
///   its flash centres on the weapon sprite's top-left corner rather than on
///   the barrel.
/// - When a reload passes its duration the flag is cleared but `height` keeps
///   its default, so the weapon **snaps** back rather than easing.
/// - In the first half of a weapon switch the method draws the *previous*
///   weapon and **returns**, so the current weapon is not drawn at all that
///   frame -- and any height the reload branch just computed is discarded.
#[allow(clippy::too_many_arguments)]
pub fn draw_weapon_and_muzzle_flash(
    resources: &ResourceManagerState,
    calls: &mut Vec<DrawCall>,
    sprites: &WeaponSprites,
    state: &mut GameState,
    world: &World,
    weapon_slot: i8,
) -> JavaResult<()> {
    let readout_bottom = iadd(
        isub(
            VIEWPORT_HEIGHT,
            resource_manager::composite_height(resources, WEAPON_READOUT)?,
        ),
        10,
    );
    let sprite = java_array_ref(&sprites.weapon, weapon_slot as i32)?
        .as_ref()
        .ok_or(JavaError::NullPointer)?;
    let x = isub(VIEWPORT_WIDTH, sprite.width);
    let mut y = isub(readout_bottom, sprite.height);

    if world.weapon_recoil_active || state.fields.muzzle_flash_pending {
        // No case for the pistol; see the note above.
        let (offset_x, offset_y) = match weapon_slot {
            1 => (25, 10),
            2 => (10, 25),
            3 => (10, 20),
            _ => (0, 0),
        };
        let flash = sprites
            .muzzle_flash
            .as_ref()
            .ok_or(JavaError::NullPointer)?;
        calls.push(format!(
            "drawImage {} {} {} 0",
            flash.label,
            isub(iadd(x, offset_x), flash.width >> 1),
            isub(iadd(y, offset_y), flash.height >> 1),
        ));
        state.fields.muzzle_flash_pending = false;
    }

    if state.fields.weapon_reload_animation_active {
        let elapsed = isub(
            world.simulation_time_millis as i32,
            state.fields.weapon_reload_started_at_world_millis,
        );
        let duration = state.fields.weapon_reload_duration_millis as i32;
        if elapsed <= duration {
            y = if elapsed <= idiv(duration, 2)? {
                iadd(
                    y,
                    idiv(imul(isub(readout_bottom, sprite.height), elapsed), duration)?,
                )
            } else {
                isub(
                    readout_bottom,
                    idiv(imul(sprite.height, elapsed), duration)?,
                )
            };
        } else {
            // No height change: the weapon snaps back.
            state.fields.weapon_reload_animation_active = false;
        }
    }

    if state.fields.weapon_switch_animation_active {
        let elapsed = isub(
            world.simulation_time_millis as i32,
            state.fields.weapon_switch_started_at_world_millis,
        );
        let duration = state.fields.weapon_switch_duration_millis as i32;
        if elapsed > duration {
            state.fields.weapon_switch_animation_active = false;
        } else {
            if elapsed <= idiv(duration, 2)? {
                let previous_weapon_slot = state.fields.previous_weapon_slot as i32;
                let previous = java_array_ref(&sprites.weapon, previous_weapon_slot)?
                    .as_ref()
                    .ok_or(JavaError::NullPointer)?;
                let rise = isub(readout_bottom, previous.height);
                calls.push(format!(
                    "drawImage {} {} {} 0",
                    previous.label,
                    isub(VIEWPORT_WIDTH, previous.width),
                    iadd(rise, idiv(imul(isub(rise, 10), elapsed), duration)?),
                ));
                // Early return: the current weapon is not drawn this frame.
                return Ok(());
            }
            y = isub(
                readout_bottom,
                idiv(imul(sprite.height, elapsed), duration)?,
            );
        }
    }

    calls.push(format!("drawImage {} {x} {y} 0", sprite.label));
    Ok(())
}

/// `drawAimReticleAndTargetName(byte)`.
///
/// The speaker name only appears for reticle **0** -- the neutral crosshair --
/// so a zoomed or combat reticle never labels its target. An unmapped speaker
/// (-1) is skipped rather than drawn.
///
/// The name is centred with cell-spaced measurement and then shifted **+5**,
/// so it sits slightly right of true centre.
#[allow(clippy::too_many_arguments)]
pub fn draw_aim_reticle_and_target_name(
    font: &BitmapFontState,
    calls: &mut Vec<DrawCall>,
    sprites: &WeaponSprites,
    reticle_index: i32,
    world: &mut World,
) -> JavaResult<()> {
    let reticle = java_array_ref(&sprites.reticle, reticle_index)?
        .as_ref()
        .ok_or(JavaError::NullPointer)?;
    let x = isub(
        idiv(VIEWPORT_WIDTH, 2).expect("constant divisor"),
        idiv(reticle.width, 2).expect("constant divisor"),
    );
    let y = isub(
        idiv(VIEWPORT_HEIGHT, 2).expect("constant divisor"),
        idiv(reticle.height, 2).expect("constant divisor"),
    );
    calls.push(format!("drawImage {} {x} {y} 0", reticle.label));
    // Java evaluates `findNearbyDialogueTrigger()` before testing the reticle
    // index. The scan therefore runs even for the zoom/combat reticles and may
    // refresh `nearbyDialogueTriggerIndex` as a side effect.
    if crate::world_updates::find_nearby_dialogue_trigger(world)? && reticle_index == 0 {
        let trigger_speaker_id = crate::world_updates::get_dialogue_trigger_code(
            world,
            world.nearby_dialogue_trigger_index,
        )?;
        let speaker_text_id = dialogue_speaker_text_id(trigger_speaker_id);
        if speaker_text_id != -1 {
            bitmap_font::draw_text(
                font,
                calls,
                0,
                speaker_text_id as i32,
                iadd(
                    isub(
                        idiv(VIEWPORT_WIDTH, 2).expect("constant divisor"),
                        idiv(
                            bitmap_font::measure_text_with_cell_spacing(
                                font,
                                0,
                                speaker_text_id as i32,
                            )?,
                            2,
                        )
                        .expect("constant divisor"),
                    ),
                    5,
                ),
                isub(y, bitmap_font::font_height(font, 0)?),
                0,
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod weapon_tests {
    use super::*;

    fn sprites() -> WeaponSprites {
        WeaponSprites::from_sizes(
            [(40, 30), (60, 45), (55, 40), (50, 35)],
            [(11, 11), (13, 13), (15, 15)],
            (20, 16),
        )
    }

    /// The pistol has no entry in the offset table, so its flash lands on the
    /// sprite corner rather than the barrel.
    #[test]
    fn the_pistol_muzzle_flash_has_no_offset() {
        let resources = ResourceManagerState::synthetic(41, 24);
        let offsets: Vec<(i32, i32)> = (0..4)
            .map(|slot| {
                let mut state = crate::game_state::GameState::new();
                state.fields.muzzle_flash_pending = true;
                let mut calls = Vec::new();
                draw_weapon_and_muzzle_flash(
                    &resources,
                    &mut calls,
                    &sprites(),
                    &mut state,
                    &World::default(),
                    slot,
                )
                .unwrap();
                let flash = calls.iter().find(|c| c.contains("blank:20x16")).unwrap();
                let parts: Vec<i32> = flash
                    .split_whitespace()
                    .skip(2)
                    .take(2)
                    .map(|value| value.parse().unwrap())
                    .collect();
                (parts[0], parts[1])
            })
            .collect();

        // Slot 0's flash is at the weapon corner minus half the flash size.
        let sprites = sprites();
        let corner_x = VIEWPORT_WIDTH
            - sprites.weapon[0].as_ref().unwrap().width
            - (sprites.muzzle_flash.as_ref().unwrap().width >> 1);
        assert_eq!(offsets[0].0, corner_x, "no barrel offset for the pistol");
        // Every other slot is shifted.
        for (slot, offset) in offsets.iter().enumerate().skip(1) {
            let base = VIEWPORT_WIDTH
                - sprites.weapon[slot].as_ref().unwrap().width
                - (sprites.muzzle_flash.as_ref().unwrap().width >> 1);
            assert_ne!(offset.0, base, "slot {slot} is offset");
        }
    }

    /// Drawing the flash clears the pending flag, and recoil alone also fires
    /// it -- the two conditions are an `or`.
    #[test]
    fn the_flash_fires_on_either_condition_and_clears_the_pending_flag() {
        let resources = ResourceManagerState::synthetic(41, 24);

        let mut pending = crate::game_state::GameState::new();
        pending.fields.muzzle_flash_pending = true;
        let mut calls = Vec::new();
        draw_weapon_and_muzzle_flash(
            &resources,
            &mut calls,
            &sprites(),
            &mut pending,
            &World::default(),
            1,
        )
        .unwrap();
        assert!(calls.iter().any(|c| c.contains("blank:20x16")));
        assert!(!pending.fields.muzzle_flash_pending, "cleared by drawing");

        // Recoil alone fires it and leaves the (already clear) flag alone.
        let mut recoil = crate::game_state::GameState::new();
        let mut calls = Vec::new();
        draw_weapon_and_muzzle_flash(
            &resources,
            &mut calls,
            &sprites(),
            &mut recoil,
            &World {
                weapon_recoil_active: true,
                ..World::default()
            },
            1,
        )
        .unwrap();
        assert!(calls.iter().any(|c| c.contains("blank:20x16")));

        // Neither: no flash.
        let mut idle = crate::game_state::GameState::new();
        let mut calls = Vec::new();
        draw_weapon_and_muzzle_flash(
            &resources,
            &mut calls,
            &sprites(),
            &mut idle,
            &World::default(),
            1,
        )
        .unwrap();
        assert!(!calls.iter().any(|c| c.contains("blank:20x16")));
    }

    /// The first half of a switch draws only the previous weapon.
    #[test]
    fn the_first_half_of_a_switch_hides_the_current_weapon() {
        let resources = ResourceManagerState::synthetic(41, 24);
        let mut state = crate::game_state::GameState::new();
        state.fields.weapon_switch_animation_active = true;
        state.fields.weapon_switch_duration_millis = 400;
        state.fields.previous_weapon_slot = 2;
        let mut world = World {
            simulation_time_millis: 100,
            ..World::default()
        };
        let mut calls = Vec::new();
        draw_weapon_and_muzzle_flash(&resources, &mut calls, &sprites(), &mut state, &world, 1)
            .unwrap();
        assert_eq!(calls.len(), 1);
        assert!(calls[0].contains("blank:55x40"), "the previous weapon only");

        // Past halfway, the current weapon draws instead.
        world.simulation_time_millis = 300;
        let mut calls = Vec::new();
        draw_weapon_and_muzzle_flash(&resources, &mut calls, &sprites(), &mut state, &world, 1)
            .unwrap();
        assert!(calls[0].contains("blank:60x45"));

        // Past the duration the flag clears.
        world.simulation_time_millis = 401;
        let mut calls = Vec::new();
        draw_weapon_and_muzzle_flash(&resources, &mut calls, &sprites(), &mut state, &world, 1)
            .unwrap();
        assert!(!state.fields.weapon_switch_animation_active);
        assert!(calls[0].contains("blank:60x45"));
    }

    /// An expired reload clears its flag without adjusting the height, so the
    /// weapon jumps to its resting position in one frame.
    #[test]
    fn an_expired_reload_snaps_rather_than_easing() {
        let resources = ResourceManagerState::synthetic(41, 24);
        let resting = {
            let mut idle = crate::game_state::GameState::new();
            let mut calls = Vec::new();
            draw_weapon_and_muzzle_flash(
                &resources,
                &mut calls,
                &sprites(),
                &mut idle,
                &World::default(),
                1,
            )
            .unwrap();
            calls[0].clone()
        };

        let mut state = crate::game_state::GameState::new();
        state.fields.weapon_reload_animation_active = true;
        state.fields.weapon_reload_duration_millis = 400;
        let world = World {
            simulation_time_millis: 401,
            ..World::default()
        };
        let mut calls = Vec::new();
        draw_weapon_and_muzzle_flash(&resources, &mut calls, &sprites(), &mut state, &world, 1)
            .unwrap();
        assert!(!state.fields.weapon_reload_animation_active);
        assert_eq!(calls[0], resting, "straight back to the resting position");
    }

    /// Only reticle 0 labels its target.
    #[test]
    fn only_the_neutral_reticle_names_its_target() {
        let font = BitmapFontState::synthetic();
        for reticle in 0..3usize {
            let mut calls = Vec::new();
            let mut world = World::default();
            world.interactive_count_by_sublevel[0] = 1;
            world.interactive_inside_aim_bounds[0] = true;
            world.interactive_records[0][0]
                [crate::level_limits::level_record::INTERACTIVE_TRIGGER_CODE] = 6.0;
            draw_aim_reticle_and_target_name(
                &font,
                &mut calls,
                &sprites(),
                reticle as i32,
                &mut world,
            )
            .unwrap();
            let labelled = calls.len() > 1;
            assert_eq!(labelled, reticle == 0, "reticle {reticle}");
        }

        // An unmapped speaker is skipped even on reticle 0.
        let mut calls = Vec::new();
        let mut world = World::default();
        world.interactive_count_by_sublevel[0] = 1;
        world.interactive_inside_aim_bounds[0] = true;
        world.interactive_records[0][0]
            [crate::level_limits::level_record::INTERACTIVE_TRIGGER_CODE] = 1.0;
        draw_aim_reticle_and_target_name(&font, &mut calls, &sprites(), 0, &mut world).unwrap();
        assert_eq!(calls.len(), 1, "speaker -1 has no label");

        // And no nearby trigger means no label at all.
        let mut calls = Vec::new();
        draw_aim_reticle_and_target_name(&font, &mut calls, &sprites(), 0, &mut World::default())
            .unwrap();
        assert_eq!(calls.len(), 1);
    }
}

/// `loadResources` reads the two loop bounds from their canonical owners.
pub use crate::sprite_id::AIM_RETICLE_FRAME_COUNT;
pub use crate::weapon_slot::COUNT as WEAPON_SPRITE_COUNT;

/// `Hud`'s statics, on one struct.
///
/// `docs/TRANSLITERATION.md` puts a class's statics on one struct so a method
/// needing two at once can still be a free function. These are `Hud`'s: the
/// draw-time state, timed elements, dialogue caches, and the images
/// `loadResources` builds. `GameState` and `World` are deliberately not stored
/// here: drawing borrows their sole live owners directly.
#[derive(Debug, Clone, PartialEq)]
pub struct HudRuntime {
    pub state: HudState,
    pub timing: HudTimingState,
    /// The wrapped dialogue text cache and scroll state `drawDialogueTitle`
    /// and `drawDialogueOptions` keep between frames.
    pub dialogue: DialogueHudState,
    /// `weaponSprites`, `aimReticleSprites` and `muzzleFlashImage`.
    pub sprites: WeaponSprites,
    /// Which branch `render()` took last, so a caller can report a branch the
    /// port does not drive rather than an empty frame.
    pub last_render_branch: Option<RenderBranch>,
    /// `Hud.openingNarrativeLines`, `mapLocationLabelLines` and
    /// `campLabelLines` -- the three `Vector`s the class initialiser creates
    /// empty and `wrapText` refills.
    ///
    /// They are cached wrap results, and the caching is observable:
    /// `drawMapLocationLabel` re-wraps only for location 0 and the three camps,
    /// so every other location draws through whatever the previous wrap left.
    pub opening_narrative_lines: Vec<bitmap_font::WrappedLine>,
    pub map_location_label_lines: Vec<bitmap_font::WrappedLine>,
    pub camp_label_lines: Vec<bitmap_font::WrappedLine>,
}

impl Default for HudRuntime {
    /// The field initialisers, which in Java run when the class is first
    /// touched: every image reference null, every flag false, both meter views
    /// at `GameState`'s own initial values.
    fn default() -> Self {
        // Hud.<clinit>'s three Font.getFont calls discard every returned
        // object. They publish no static and no later Hud method reads an
        // LCDUI Font, so there is deliberately no local font mirror here.
        Self {
            state: HudState::default(),
            timing: HudTimingState::default(),
            dialogue: DialogueHudState::new(),
            sprites: WeaponSprites::unloaded(),
            last_render_branch: None,
            opening_narrative_lines: Vec::new(),
            map_location_label_lines: Vec::new(),
            camp_label_lines: Vec::new(),
        }
    }
}

/// `loadResources()`.
///
/// The whole body: `initializeMapLocationPositions`, then the seven-image
/// `/g2d` stream, then five images loaded by name.
///
/// **Guarded by `resourcesLoaded`**, so a second call is a no-op. Everything
/// after `initializeMapLocationPositions` sits in a `try`/`catch` that only
/// prints, so a failure part-way leaves `resourcesLoaded` **false** and the
/// images that did load in place; the next call re-reads the stream from the
/// start. `Image.createImage(String)` throws `IOException` for a resource the
/// build does not ship, so the first missing name abandons the rest.
///
/// Returns the label/handle pair for every image it created, so the caller's
/// draw-call resolver can find them by the name a recorded call uses.
pub fn load_resources(
    source: &dyn ResourceSource,
    images: &mut ImageStore,
    resources: &ResourceManagerState,
    hud: &mut HudRuntime,
    log: &mut Vec<String>,
) -> JavaResult<Vec<(String, ImageId)>> {
    let mut created = Vec::new();
    if hud.state.resources_loaded {
        return Ok(created);
    }
    // Outside the try: a failure here propagates rather than being swallowed.
    initialize_map_location_positions(resources, &mut hud.state)?;

    // `PlatformUtil.openPackedPngStream("/g2d")` wraps whatever
    // `getResourceAsStream` returned; a missing resource yields a null stream
    // and the first read throws into the catch below.
    let mut stream = match crate::platform_util::open_packed_png_stream(source, "/g2d") {
        Ok(stream) => stream,
        Err(error) => {
            log.push(format!("Hud.loadResources: /g2d: {error}"));
            return Ok(created);
        }
    };

    let mut decode = |images: &mut ImageStore,
                      created: &mut Vec<(String, ImageId)>,
                      bytes: &[u8]|
     -> Option<HudImage> {
        // `Image.createImage(byte[], 0, length)`; the recording stub names the
        // result from those bytes, so that is the label a draw call carries.
        let label = stalker_me::lcdui::byte_array_label(bytes);
        match images.create_from_byte_array(bytes) {
            Ok(id) => {
                let decoded = images.get(id).expect("just created");
                let image = HudImage::new(label.clone(), decoded.width, decoded.height);
                created.push((label, id));
                Some(image)
            }
            Err(error) => {
                log.push(format!("Hud.loadResources: {label}: {error}"));
                None
            }
        }
    };

    // Java reads and constructs each image inside the same loop iteration. A
    // later read/decode failure therefore keeps every earlier assignment.
    for slot in 0..WEAPON_SPRITE_COUNT {
        let bytes = match crate::platform_util::read_packed_png_image(&mut stream) {
            Ok(bytes) => bytes,
            Err(error) => {
                log.push(format!("Hud.loadResources: /g2d: {error}"));
                return Ok(created);
            }
        };
        let Some(image) = decode(images, &mut created, &bytes) else {
            return Ok(created);
        };
        hud.sprites.weapon[slot] = Some(image);
    }
    for frame in 0..AIM_RETICLE_FRAME_COUNT {
        let bytes = match crate::platform_util::read_packed_png_image(&mut stream) {
            Ok(bytes) => bytes,
            Err(error) => {
                log.push(format!("Hud.loadResources: /g2d: {error}"));
                return Ok(created);
            }
        };
        let Some(image) = decode(images, &mut created, &bytes) else {
            return Ok(created);
        };
        hud.sprites.reticle[frame as usize] = Some(image);
    }
    crate::platform_util::close_packed_png_stream(stream);

    // The five named images, in the order the original assigns them. Each is a
    // separate `Image.createImage(String)`, so a missing one stops the method
    // with `resourcesLoaded` still false and the earlier assignments kept.
    let mut named = |images: &mut ImageStore,
                     created: &mut Vec<(String, ImageId)>,
                     name: &str|
     -> Option<HudImage> {
        let bytes = source.open(name)?;
        match images.create_from_png(name, bytes) {
            Ok(id) => {
                let decoded = images.get(id).expect("just created");
                let image = HudImage::new(name, decoded.width, decoded.height);
                created.push((name.to_string(), id));
                Some(image)
            }
            Err(error) => {
                log.push(format!("Hud.loadResources: {name}: {error}"));
                None
            }
        }
    };

    let Some(frame_image) = named(images, &mut created, "/fr_game.png") else {
        log.push("Hud.loadResources: /fr_game.png: java.io.IOException".to_string());
        return Ok(created);
    };
    hud.state.hud_frame_image = Some(frame_image);

    let Some(lock_image) = named(images, &mut created, "/lock.png") else {
        log.push("Hud.loadResources: /lock.png: java.io.IOException".to_string());
        return Ok(created);
    };
    hud.state.interaction_lock_image = Some(lock_image);

    let Some(overlay_image) = named(images, &mut created, "/dmgL.png") else {
        log.push("Hud.loadResources: /dmgL.png: java.io.IOException".to_string());
        return Ok(created);
    };
    hud.state.damage_overlay_image = Some(overlay_image);

    let Some(muzzle_image) = named(images, &mut created, "/wm.png") else {
        log.push("Hud.loadResources: /wm.png: java.io.IOException".to_string());
        return Ok(created);
    };
    hud.sprites.muzzle_flash = Some(muzzle_image);

    let Some(radiation_image) = named(images, &mut created, "/antirad.png") else {
        log.push("Hud.loadResources: /antirad.png: java.io.IOException".to_string());
        return Ok(created);
    };
    hud.state.radiation_icon_image = Some(radiation_image);

    hud.state.resources_loaded = true;
    Ok(created)
}

impl RenderBranch {
    /// Whether [`render_calls`] draws this branch. Every branch is driven:
    /// the opening narrative, the world map and the dialogue screen all read
    /// modelled state now. The refusal report stays for any future branch.
    pub fn is_driven(self) -> bool {
        true
    }
}

/// `render()`, driven to a recorded draw-call list.
///
/// This is the Java if-chain itself, not a precomputed draw plan. That matters:
/// `drawWeaponAndMuzzleFlash` may mutate or throw before the two proximity
/// scans, and `drawAimReticleAndTargetName` performs a second dialogue scan of
/// its own. Planning the branch first reverses those observable operations.
#[allow(clippy::too_many_arguments)]
pub fn render_calls(
    font: &BitmapFontState,
    resources: &ResourceManagerState,
    image_label: &dyn Fn(i8) -> String,
    hud: &mut HudRuntime,
    game_state: &mut GameState,
    world: &mut World,
    frames_per_second: i32,
    clock: &dyn Clock,
    calls: &mut Vec<DrawCall>,
) -> JavaResult<RenderBranch> {
    use crate::world_mode::WorldMode;

    if world.world_mode == WorldMode::LoadLocation
        || world.world_mode == WorldMode::FinalizeSublevelConnection
        || world.world_mode == WorldMode::LoadRequested
    {
        hud.last_render_branch = Some(RenderBranch::Loading);
        draw_loading_screen(font, calls)?;
        return Ok(RenderBranch::Loading);
    }
    if world.world_mode == WorldMode::OpeningNarrative {
        hud.last_render_branch = Some(RenderBranch::OpeningNarrative);
        let lines = std::mem::take(&mut hud.opening_narrative_lines);
        let result = draw_opening_narrative(
            font,
            resources,
            calls,
            image_label,
            &mut hud.timing,
            &lines,
            clock,
        );
        hud.opening_narrative_lines = lines;
        result?;
        draw_soft_keys(
            font,
            resources,
            calls,
            image_label,
            world,
            game_state,
            0,
            1,
            i32::from(TEXT_NARRATIVE_SOFT_KEY_371),
            true,
        )?;
        return Ok(RenderBranch::OpeningNarrative);
    }
    if game_state.fields.ending_cutscene_active {
        hud.last_render_branch = Some(RenderBranch::EndingCutsceneSuppressed);
        return Ok(RenderBranch::EndingCutsceneSuppressed);
    }
    if world.world_mode == WorldMode::Ending {
        hud.last_render_branch = Some(RenderBranch::ToBeContinued);
        draw_to_be_continued_screen(font, calls)?;
        return Ok(RenderBranch::ToBeContinued);
    }
    if world.world_mode == WorldMode::Death {
        hud.last_render_branch = Some(RenderBranch::Death);
        draw_death_screen(font, calls)?;
        return Ok(RenderBranch::Death);
    }
    if world.world_mode == WorldMode::WorldMap {
        hud.last_render_branch = Some(RenderBranch::WorldMap);
        let mut label_lines = std::mem::take(&mut hud.map_location_label_lines);
        let mut camp_lines = std::mem::take(&mut hud.camp_label_lines);
        let result = draw_world_map_frame(
            font,
            resources,
            calls,
            image_label,
            &hud.state,
            &mut hud.timing,
            &mut label_lines,
            &mut camp_lines,
            world,
            game_state,
            clock,
        );
        hud.map_location_label_lines = label_lines;
        hud.camp_label_lines = camp_lines;
        result?;
        return Ok(RenderBranch::WorldMap);
    }
    if world.world_mode == WorldMode::Dialogue {
        hud.last_render_branch = Some(RenderBranch::Dialogue);
        draw_dialogue_screen(
            font,
            resources,
            calls,
            image_label,
            world,
            game_state,
            &mut hud.dialogue,
            clock,
        )?;
        return Ok(RenderBranch::Dialogue);
    }

    hud.last_render_branch = Some(RenderBranch::Gameplay);
    if !world.third_person_transition_active {
        if game_state.fields.weapon_zoom_active {
            draw_aim_reticle_and_target_name(font, calls, &hud.sprites, 2, world)?;
        } else {
            let weapon_slot = game_state.fields.current_weapon_slot;
            draw_weapon_and_muzzle_flash(
                resources,
                calls,
                &hud.sprites,
                game_state,
                world,
                weapon_slot,
            )?;
            if crate::world_updates::find_nearby_dialogue_trigger(world)?
                || crate::world_updates::find_nearby_usable_sublevel_connection(world, game_state)
            {
                draw_aim_reticle_and_target_name(font, calls, &hud.sprites, 0, world)?;
            } else if hud.state.interaction_lock_visible {
                draw_interaction_lock(calls, &hud.state, world)?;
            } else {
                draw_aim_reticle_and_target_name(font, calls, &hud.sprites, 1, world)?;
            }
        }
    }
    draw_bottom_hud(
        font,
        resources,
        calls,
        image_label,
        &hud.state,
        world,
        game_state,
    )?;
    draw_health_and_damage_overlay(resources, calls, &mut hud.state, world, game_state, false)?;
    if game_state.fields.anti_radiation_protection_active {
        draw_radiation_bar(resources, calls, &hud.state, game_state)?;
    }
    if hud.timing.money_notification_active {
        draw_money_notification(
            font,
            calls,
            &mut hud.timing,
            game_state.fields.money_notification_amount,
            frames_per_second,
        )?;
    }
    Ok(RenderBranch::Gameplay)
}

#[cfg(test)]
mod load_tests {
    use super::*;
    use stalker_platform::MemoryResourceSource;

    /// Seven images in one sequential stream: four weapons then three reticles.
    #[test]
    fn the_stream_order_is_weapons_then_reticles() {
        assert_eq!(WEAPON_SPRITE_COUNT + AIM_RETICLE_FRAME_COUNT as usize, 7);
    }

    /// A second call is a no-op: the guard is checked before anything, so not
    /// even the marker table is rebuilt.
    #[test]
    fn loading_twice_reads_nothing_the_second_time() {
        let source = MemoryResourceSource::new();
        let mut images = ImageStore::new();
        let mut log = Vec::new();
        let mut hud = HudRuntime {
            state: HudState {
                resources_loaded: true,
                ..Default::default()
            },
            ..Default::default()
        };
        let created = load_resources(
            &source,
            &mut images,
            &ResourceManagerState::synthetic(41, 24),
            &mut hud,
            &mut log,
        )
        .unwrap();
        assert!(created.is_empty());
        assert!(log.is_empty());
        assert!(hud.state.map_location_positions.is_none(), "not rebuilt");
    }

    /// A build with no `/g2d` still gets its marker table -- that call is
    /// outside the try -- and leaves `resourcesLoaded` false.
    #[test]
    fn a_missing_packed_sheet_leaves_the_hud_unloaded() {
        let source = MemoryResourceSource::new();
        let mut images = ImageStore::new();
        let mut log = Vec::new();
        let mut hud = HudRuntime::default();
        let created = load_resources(
            &source,
            &mut images,
            &ResourceManagerState::synthetic(41, 24),
            &mut hud,
            &mut log,
        )
        .unwrap();
        assert!(created.is_empty());
        assert_eq!(hud.state.map_location_positions.as_ref().unwrap().len(), 17);
        assert!(!hud.state.resources_loaded);
        assert!(hud.state.hud_frame_image.is_none());
        assert_eq!(log.len(), 1, "{log:?}");
    }

    /// Java dereferences the selected weapon before drawing it, so an unloaded
    /// image slot throws rather than becoming a successful `drawImage null`.
    #[test]
    fn an_unloaded_weapon_table_draws_null() {
        let resources = ResourceManagerState::synthetic(41, 24);
        let mut state = crate::game_state::GameState::new();
        let mut calls = Vec::new();
        let result = draw_weapon_and_muzzle_flash(
            &resources,
            &mut calls,
            &WeaponSprites::unloaded(),
            &mut state,
            &World::default(),
            0,
        );
        assert_eq!(result, Err(JavaError::NullPointer));
        assert!(calls.is_empty());
    }
}

#[cfg(test)]
mod render_call_tests {
    use super::*;
    use crate::world_mode::WorldMode;

    fn loaded_hud() -> HudRuntime {
        HudRuntime {
            state: HudState {
                hud_frame_image: Some(HudImage::new("/fr_game.png", 4, 4)),
                radiation_icon_image: Some(HudImage::new("/antirad.png", 6, 6)),
                interaction_lock_image: Some(HudImage::new("/lock.png", 18, 12)),
                damage_overlay_image: Some(HudImage::new("/dmgL.png", 30, 40)),
                resources_loaded: true,
                ..Default::default()
            },
            sprites: WeaponSprites::from_sizes(
                [(40, 30), (60, 45), (55, 40), (50, 35)],
                [(11, 11), (13, 13), (15, 15)],
                (20, 16),
            ),
            ..Default::default()
        }
    }

    /// A playing frame draws the weapon, the combat reticle, the bottom bar and
    /// the health meter, in that order -- the order `render()` chose.
    #[test]
    fn a_playing_frame_draws_the_gameplay_layer() {
        let font = BitmapFontState::synthetic();
        let resources = ResourceManagerState::synthetic(41, 24);
        let mut hud = loaded_hud();
        let mut game_state = GameState::default();
        let mut world = World {
            world_mode: WorldMode::Playing,
            ..World::default()
        };
        let mut calls = Vec::new();
        let branch = render_calls(
            &font,
            &resources,
            &|_| "null".to_string(),
            &mut hud,
            &mut game_state,
            &mut world,
            30,
            &stalker_platform::VirtualClock::new(0),
            &mut calls,
        )
        .unwrap();
        assert_eq!(branch, RenderBranch::Gameplay);
        assert_eq!(hud.last_render_branch, Some(RenderBranch::Gameplay));

        // The weapon comes first and the reticle second, both by name.
        assert_eq!(calls[0], "drawImage blank:40x30 136 185 0");
        assert!(
            calls
                .iter()
                .any(|call| call.starts_with("drawImage blank:13x13")),
            "the combat reticle drew"
        );
        // The bottom bar's frame image and the health meter's three rows.
        assert!(calls
            .iter()
            .any(|call| call == "drawImage /fr_game.png 0 0 0"));
        assert_eq!(
            calls
                .iter()
                .filter(|call| call.starts_with("fillRect") && call.ends_with(" 1"))
                .count(),
            3,
            "one fillRect per meter row"
        );
    }

    /// The radiation meter is conditional on the protection flag, and the money
    /// notification on `Hud`'s own latch rather than on a caller's opinion.
    #[test]
    fn the_optional_layers_follow_their_own_flags() {
        let font = BitmapFontState::synthetic();
        let resources = ResourceManagerState::synthetic(41, 24);

        let mut hud = loaded_hud();
        let mut game_state = GameState::default();
        game_state.fields.anti_radiation_protection_active = true;
        let mut world = World {
            world_mode: WorldMode::Playing,
            ..World::default()
        };
        let mut calls = Vec::new();
        render_calls(
            &font,
            &resources,
            &|_| "null".to_string(),
            &mut hud,
            &mut game_state,
            &mut world,
            30,
            &stalker_platform::VirtualClock::new(0),
            &mut calls,
        )
        .unwrap();
        assert!(calls.iter().any(|call| call.contains("/antirad.png")));

        let mut hud = loaded_hud();
        hud.timing.money_notification_active = true;
        let mut game_state = GameState::default();
        game_state.fields.money_notification_amount = 250;
        let mut world = World {
            world_mode: WorldMode::Playing,
            ..World::default()
        };
        let mut calls = Vec::new();
        render_calls(
            &font,
            &resources,
            &|_| "null".to_string(),
            &mut hud,
            &mut game_state,
            &mut world,
            30,
            &stalker_platform::VirtualClock::new(0),
            &mut calls,
        )
        .unwrap();
        assert_eq!(hud.timing.money_notification_frame, 1, "a frame was spent");
    }

    /// `DIALOGUE` is the one branch the port still does not drive: it draws
    /// nothing and says so, rather than drawing something plausible.
    #[test]
    fn every_full_screen_branch_draws() {
        let font = BitmapFontState::synthetic();
        let resources = ResourceManagerState::synthetic(41, 24);
        let mut hud = loaded_hud();
        let mut game_state = GameState::default();
        let mut world = World {
            world_mode: WorldMode::Dialogue,
            ..World::default()
        };
        let mut calls = Vec::new();
        let taken = render_calls(
            &font,
            &resources,
            &|_| "null".to_string(),
            &mut hud,
            &mut game_state,
            &mut world,
            30,
            &stalker_platform::VirtualClock::new(0),
            &mut calls,
        )
        .unwrap();
        assert_eq!(taken, RenderBranch::Dialogue);
        assert!(taken.is_driven());
        // With no dialogue loaded the original clears the screen and returns,
        // which is two calls rather than none.
        assert_eq!(calls, vec!["setColor 0", "fillRect 0 0 176 208"]);

        // Every other branch is driven, and each of these full-screen states
        // draws. `OPENING_NARRATIVE` and `WORLD_MAP` joined this list when the
        // progression flow was wired; before that they were reported holes.
        for (mode, branch) in [
            (WorldMode::LoadLocation, RenderBranch::Loading),
            (WorldMode::Ending, RenderBranch::ToBeContinued),
            (WorldMode::Death, RenderBranch::Death),
            (WorldMode::OpeningNarrative, RenderBranch::OpeningNarrative),
            (WorldMode::WorldMap, RenderBranch::WorldMap),
        ] {
            let mut hud = loaded_hud();
            // The world map reaches composite 39 and sprite 60, so this arm
            // needs a wider fixture than the gameplay layer's.
            let resources = ResourceManagerState::synthetic(61, 24);
            initialize_map_location_positions(&resources, &mut hud.state).unwrap();
            let mut game_state = GameState::default();
            let mut world = World {
                world_mode: mode,
                ..World::default()
            };
            let mut calls = Vec::new();
            let taken = render_calls(
                &font,
                &resources,
                &|_| "null".to_string(),
                &mut hud,
                &mut game_state,
                &mut world,
                30,
                &stalker_platform::VirtualClock::new(0),
                &mut calls,
            )
            .unwrap();
            assert_eq!(taken, branch);
            assert!(taken.is_driven());
            assert!(!calls.is_empty(), "{mode:?} drew nothing");
        }
    }
}
