//! The strip-grid alignment gate.
//!
//! A playtest caught the trade screen's player strip painting its icons two
//! pixels below the authored grid — over the grid's bottom line and into the
//! panel bezel — because the recovered `initializeSharedWidgets` shift that
//! belongs to the equipment background's art had been applied to every
//! strip. The art alone decides where a grid is, so this gate measures the
//! shipped panels: it finds each strip's painted grid lines in a rendered
//! empty screen, then asserts that item sprites stay inside the two-row cell
//! band and that the selection outline closes exactly on the band's edge
//! rows. The [`stalker_present::inventory`] `StripGrid` constants are data;
//! these measurements are what keep them honest.

use std::path::PathBuf;
use std::sync::Arc;

use stalker_content::{ContentDatabase, LevelId};
use stalker_engine::{GameConfig, GameSession, GameSnapshot, InputCommand, ShopScreen, ShopState};
use stalker_present::inventory::{EquipmentChrome, ExchangeChrome, EQUIPPED_OUTLINE_COLOR};
use stalker_present::pack::ChromePack;
use stalker_present::sprites::{composite_id, composite_part_x, composite_part_y};
use stalker_present::surface::Surface;
use stalker_present::{FAITHFUL_LOGICAL_HEIGHT, FAITHFUL_LOGICAL_WIDTH};

fn jar_bytes() -> Option<Vec<u8>> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_originals/nokia-n70_ru.jar");
    std::fs::read(path).ok()
}

/// The authored grid-line gray of the recovered panel art.
const GRID_LINE_RGB: [u8; 3] = [36, 37, 38];

/// The strip's two-row cell band is sixteen pixels: top line row inclusive,
/// bottom line row exclusive.
const STRIP_BAND_HEIGHT: i32 = 16;

struct Fixture {
    pack: ChromePack,
    snapshot: GameSnapshot,
    empty_snapshot: GameSnapshot,
    shop: ShopState,
    empty_shop: ShopState,
}

fn fixture() -> Option<Fixture> {
    let jar = jar_bytes()?;
    let content = Arc::new(ContentDatabase::import_jar(&jar).ok()?);
    let pack = ChromePack::from_content(&content).ok()?;
    let mut session = GameSession::new(Arc::clone(&content), GameConfig::default()).ok()?;
    session.load_level(&LevelId::new("levels/l0").ok()?).ok()?;
    session
        .advance(16, vec![InputCommand::DismissNarrative])
        .ok()?;
    // A three-cell armor and a one-cell supply cover both row phases.
    session
        .give_item(stalker_engine::items::item_id::LEATHER_JACKET)
        .ok()?;
    session
        .give_item(stalker_engine::items::item_id::FIELD_FIRST_AID_KIT)
        .ok()?;
    session.advance(32, Vec::new()).ok()?;
    let snapshot = session.snapshot();
    let shop = ShopState {
        screen: ShopScreen::Trade,
        counterparty_count: 2,
        counterparty_items: vec![
            stalker_engine::items::item_id::AKS_74U_MAGAZINE,
            stalker_engine::items::item_id::AK_47,
        ],
        player_item_ids: snapshot.inventory.iter().map(|item| item.id).collect(),
        counterparty_items_free: false,
        player_panel_active: true,
        player_selected: 0,
        counterparty_selected: 0,
        player_count: snapshot.inventory.len() as i32,
        entity_index: 0,
    };
    let mut empty_snapshot = snapshot.clone();
    empty_snapshot.inventory.clear();
    let mut empty_shop = shop.clone();
    empty_shop.counterparty_items.clear();
    empty_shop.counterparty_count = 0;
    empty_shop.player_item_ids.clear();
    empty_shop.player_count = 0;
    Some(Fixture {
        pack,
        snapshot,
        empty_snapshot,
        shop,
        empty_shop,
    })
}

fn surface() -> Surface {
    let mut surface = Surface::new(FAITHFUL_LOGICAL_WIDTH, FAITHFUL_LOGICAL_HEIGHT);
    surface.begin_frame();
    surface
}

fn rgb(surface: &Surface, x: i32, y: i32) -> [u8; 3] {
    let index = ((y * surface.width() as i32 + x) * 4) as usize;
    let rgba = surface.rgba();
    [rgba[index], rgba[index + 1], rgba[index + 2]]
}

/// The strip's anchor x-extent: where in a row grid-line pixels are counted.
fn strip_columns(pack: &ChromePack, top_part: i32, bottom_part: i32) -> (i32, i32) {
    let panel = composite_id::INVENTORY_PANEL;
    (
        composite_part_x(pack, panel, top_part),
        composite_part_x(pack, panel, bottom_part),
    )
}

/// Finds the painted grid's top line in the art: the first row around the
/// anchor whose strip columns are mostly the authored line gray, with the
/// closing line one band below it. Measured, not assumed — the search window
/// is anchored, but the returned row is the art's.
fn measured_band_top(
    empty: &Surface,
    pack: &ChromePack,
    top_part: i32,
    bottom_part: i32,
    label: &str,
) -> i32 {
    let (left, right) = strip_columns(pack, top_part, bottom_part);
    let anchor_y = composite_part_y(pack, composite_id::INVENTORY_PANEL, top_part);
    let is_line_row = |y: i32| {
        let hits = (left..right)
            .filter(|&x| rgb(empty, x, y) == GRID_LINE_RGB)
            .count() as i32;
        hits > (right - left) / 2
    };
    let top = (anchor_y - 4..anchor_y + 8)
        .find(|&y| is_line_row(y))
        .unwrap_or_else(|| panic!("{label}: no painted grid line near anchor y {anchor_y}"));
    assert!(
        is_line_row(top + STRIP_BAND_HEIGHT),
        "{label}: the closing grid line sits one band below the top line"
    );
    top
}

/// Asserts one rendered strip against its measured band: every item pixel
/// (full-vs-empty difference) inside the band, and the focused selection
/// outline closing exactly on the band's first and last rows.
fn assert_strip_on_band(
    full: &Surface,
    empty: &Surface,
    pack: &ChromePack,
    top_part: i32,
    bottom_part: i32,
    outlined: bool,
    label: &str,
) {
    let band_top = measured_band_top(empty, pack, top_part, bottom_part, label);
    let (left, right) = strip_columns(pack, top_part, bottom_part);
    let mut item_rows = Vec::new();
    for y in band_top - 4..band_top + STRIP_BAND_HEIGHT + 4 {
        let differing = (left..right)
            .filter(|&x| rgb(full, x, y) != rgb(empty, x, y))
            .count();
        if differing > 0 {
            item_rows.push(y);
        }
    }
    assert!(
        !item_rows.is_empty(),
        "{label}: the carried fixture items must paint rows"
    );
    let low = *item_rows.first().unwrap();
    let high = *item_rows.last().unwrap();
    assert!(
        low >= band_top && high < band_top + STRIP_BAND_HEIGHT,
        "{label}: item rows {low}..{high} escape the painted band \
         {band_top}..{}",
        band_top + STRIP_BAND_HEIGHT
    );
    if outlined {
        let outline_color = [
            (EQUIPPED_OUTLINE_COLOR >> 16) as u8,
            (EQUIPPED_OUTLINE_COLOR >> 8) as u8,
            EQUIPPED_OUTLINE_COLOR as u8,
        ];
        let outline_rows: Vec<i32> = (band_top - 4..band_top + STRIP_BAND_HEIGHT + 4)
            .filter(|&y| (left..right).any(|x| rgb(full, x, y) == outline_color))
            .collect();
        assert_eq!(
            (outline_rows.first(), outline_rows.last()),
            (Some(&band_top), Some(&(band_top + STRIP_BAND_HEIGHT - 1))),
            "{label}: the selection outline closes on the band's edge rows"
        );
    }
}

/// The chrome reads the player list through the snapshot's own open shop, so
/// the fabricated `ShopState` must live inside the gameplay it renders with.
fn with_shop(base: &GameSnapshot, shop: &ShopState) -> GameSnapshot {
    let mut snapshot = base.clone();
    snapshot.gameplay.as_mut().unwrap().shop = Some(shop.clone());
    snapshot
}

#[test]
fn exchange_strips_sit_on_the_painted_grid() {
    let Some(fixture) = fixture() else {
        return; // original archives are intentionally not distributed
    };
    let pack = &fixture.pack;
    for screen in [ShopScreen::Trade, ShopScreen::Transfer] {
        // Player focus and counterparty focus, so both outlines get checked.
        for player_focused in [true, false] {
            let mut shop = fixture.shop.clone();
            shop.screen = screen;
            shop.player_panel_active = player_focused;
            let mut empty_shop = fixture.empty_shop.clone();
            empty_shop.screen = screen;
            empty_shop.player_panel_active = player_focused;
            let snapshot = with_shop(&fixture.snapshot, &shop);
            let empty_snapshot = with_shop(&fixture.empty_snapshot, &empty_shop);
            let mut full = surface();
            ExchangeChrome::open(
                pack,
                screen,
                &shop,
                snapshot.gameplay.as_ref().unwrap(),
                &snapshot.inventory,
                0,
            )
            .render(&mut full, pack, &snapshot, &shop, 0);
            let mut empty = surface();
            ExchangeChrome::open(
                pack,
                screen,
                &empty_shop,
                empty_snapshot.gameplay.as_ref().unwrap(),
                &empty_snapshot.inventory,
                0,
            )
            .render(&mut empty, pack, &empty_snapshot, &empty_shop, 0);
            let label = format!("{screen:?} player strip (focused {player_focused})");
            assert_strip_on_band(&full, &empty, pack, 14, 15, player_focused, &label);
            let label = format!("{screen:?} counterparty strip (focused {player_focused})");
            assert_strip_on_band(&full, &empty, pack, 0, 1, !player_focused, &label);
        }
    }
}

#[test]
fn equipment_strip_sits_on_its_background_grid() {
    let Some(fixture) = fixture() else {
        return; // original archives are intentionally not distributed
    };
    let pack = &fixture.pack;
    let mut carousel_context = 0i32;
    let mut full = surface();
    EquipmentChrome::open(pack, &fixture.snapshot.inventory, 0).render(
        &mut full,
        pack,
        &fixture.snapshot,
        0,
        &mut carousel_context,
    );
    let mut empty = surface();
    EquipmentChrome::open(pack, &fixture.empty_snapshot.inventory, 0).render(
        &mut empty,
        pack,
        &fixture.empty_snapshot,
        0,
        &mut carousel_context,
    );
    // The equipment strip always outlines its selection; with an empty
    // inventory the outline still draws, so it cancels in the diff and only
    // the full render's icons remain.
    assert_strip_on_band(&full, &empty, pack, 14, 15, true, "equipment strip");
}
