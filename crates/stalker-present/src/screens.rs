//! The recovered menu screens and the shared play-flow state machine.
//!
//! `MainMenuChrome` is `MainMenuScreen` (stable frame plus the 20-pixel
//! per-paint label slide), `OpeningNarrative` is `Hud.drawOpeningNarrative`'s
//! bytecode-proven fixed arithmetic, and `ListChrome` is the in-game pause
//! menu (`ListMenuScreen` with `ListMenuContext.PAUSE_MENU` over
//! `FramedScreen`) plus its journal sub-list. `PlayChrome` strings them
//! together for hosts: raw chrome inputs go in, engine `InputCommand`s and
//! host actions come out, and the engine remains the only gameplay owner.
//!
//! Known approximations (documented, not hidden):
//! - The label slide and cursor animation advance per rendered frame / on the
//!   wall clock; the original advances per paint at the device frame rate.
//! - "Play more games" draws as recovered. The N70 manifest's missing
//!   `SiteURL` is supplied by modern policy as <https://www.stalker2.com/>;
//!   opening it remains a host action rather than browser logic in the menu.
//!
//! Help and About route to [`InformationChrome`] (the recovered
//! `InformationScreen`); the pause menu's Inventory and Character rows route
//! to the recovered [`crate::inventory`] screens, whose equip toggle and
//! attribute upgrade travel back to the engine as [`ChromeAction`]s.
//!
//! The opening narrative is a true engine mode (`PlayMode::OpeningNarrative`),
//! exactly as the bytecode models it: the session keeps advancing while the
//! narrative shows (the simulation clock runs under it), and both recovered
//! dismissals — the right-soft skip and the scroll running out on the paint
//! side — reach the engine as `InputCommand::DismissNarrative`. The main
//! menu, by contrast, is genuinely MIDlet-screen-side in the original
//! (`MainMenuScreen`; no world mode), so it stays host chrome and never
//! advances the session.

use stalker_audio::director::ScreenKind;
use stalker_engine::locations::MAP_LOCATION_ORDER;
use stalker_engine::{GameEvent, GameplayState, InputCommand, PlayMode};

use crate::hud::{self, text_id};
use crate::inventory::{
    CharacterChrome, CharacterOutcome, EquipmentChrome, EquipmentOutcome, ExchangeChrome,
    ExchangeOutcome,
};
use crate::pack::ChromePack;
use crate::sprites::{
    composite_id, composite_part_bounds, composite_part_x, draw_composite, draw_sprite, sprite_id,
};
use crate::surface::Surface;
use crate::text::{
    draw_glyph_run, draw_text, draw_wrapped_text, measure_glyphs, measure_text_with_cell_spacing,
    wrap_text,
};
use crate::{FAITHFUL_LOGICAL_HEIGHT as HEIGHT_U32, FAITHFUL_LOGICAL_WIDTH as WIDTH_U32};

const WIDTH: i32 = WIDTH_U32 as i32;
const HEIGHT: i32 = HEIGHT_U32 as i32;

/// `UiLayout` constants (statically initialized from the 176x208 canvas).
const UI_LINE_HEIGHT: i32 = 15;
const MENU_TRANSITION_CLIP_HEIGHT: i32 = UI_LINE_HEIGHT + 1 + 3;
const MENU_TRANSITION_CLIP_TOP_Y: i32 = HEIGHT - MENU_TRANSITION_CLIP_HEIGHT;
const MENU_CENTER_X: i32 = WIDTH >> 1;
const MENU_BASELINE_Y: i32 = HEIGHT - 3;
const LIST_ROW_HEIGHT: i32 = UI_LINE_HEIGHT + 6;

/// `FramedScreen` content bounds.
const CONTENT_X: i32 = 35;
const CONTENT_Y: i32 = 45;
const CONTENT_WIDTH: i32 = 105;
const CONTENT_HEIGHT: i32 = 125;
const SCROLLBAR_TRACK_HEIGHT: i32 = 148;

/// `UiLayout.mainMenuTextIdsWithoutLoad` / `WithLoad`.
// The recovered rows 26 ("Play more games", `OPEN_SITE_THEN_EXIT`) and 27
// ("Exit") are deliberately absent from the shipped menu: a web page has
// nowhere to exit to, the desktop window has its own close button, and the
// 2007 portal the site row pointed at is gone.
const MAIN_MENU_WITHOUT_LOAD: [usize; 5] = [20, 21, 23, 24, 25];
const MAIN_MENU_WITH_LOAD: [usize; 6] = [20, 21, 22, 23, 24, 25];

/// The in-game list is one semantic table: recovered rows keep their text
/// slots, while the two modern single-slot save rows read localized labels
/// from the active language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PauseMenuRow {
    Resume,
    ToMainMenu,
    SaveGame,
    LoadGame,
    Settings,
    Inventory,
    Character,
    Map,
    Journal,
}

const PAUSE_MENU_ROWS: [PauseMenuRow; 9] = [
    PauseMenuRow::Resume,
    PauseMenuRow::SaveGame,
    PauseMenuRow::LoadGame,
    PauseMenuRow::Inventory,
    PauseMenuRow::Character,
    PauseMenuRow::Map,
    PauseMenuRow::Journal,
    PauseMenuRow::Settings,
    PauseMenuRow::ToMainMenu,
];

fn visible_pause_menu_rows(save_available: bool) -> impl Iterator<Item = PauseMenuRow> {
    PAUSE_MENU_ROWS
        .into_iter()
        .filter(move |row| save_available || *row != PauseMenuRow::LoadGame)
}

impl PauseMenuRow {
    fn legacy_text_id(self) -> Option<usize> {
        Some(match self {
            Self::Resume => 57,
            Self::ToMainMenu => 58,
            Self::Settings => 23,
            Self::Inventory => 50,
            Self::Character => 51,
            Self::Map => 56,
            Self::Journal => 367,
            Self::SaveGame | Self::LoadGame => return None,
        })
    }

    fn enabled(
        self,
        snapshot: &stalker_engine::GameSnapshot,
        save_available: bool,
        save_allowed: bool,
    ) -> bool {
        match self {
            Self::SaveGame => save_allowed,
            Self::LoadGame => save_available,
            Self::Map => snapshot.flags.contains("map-available"),
            Self::Journal => !ListChrome::journal_items(snapshot).is_empty(),
            _ => true,
        }
    }
}

/// What one selected main-menu row asks the host to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuEntryAction {
    /// "New game": start the campaign (opening narrative first).
    NewGame,
    /// "Loading": restore the host's persisted save.
    LoadSave,
    /// "Settings": the visible sound and language options.
    Settings,
    /// "Help": the recovered InformationScreen, context 1.
    Help,
    /// "About": the recovered InformationScreen, context 2 (credits).
    About,
    /// Recovered rows with no reachable destination, such as the unreachable
    /// "Continue" row.
    Unsupported,
}

/// `MainMenuScreen`: the stable frame and the recovered slide animation.
#[derive(Debug, Clone)]
pub struct MainMenuChrome {
    /// Selected row by stable text identity. The host's save slot may insert
    /// text 22 at any time; storing the displayed index would then silently
    /// move the cursor to another action.
    selected_text: usize,
    previous_text: usize,
    /// `MenuAnimationState`: -1 stable, 2 forward, 1 backward.
    animation: i32,
    incoming_x: i32,
    outgoing_x: i32,
}

impl MainMenuChrome {
    pub fn new() -> Self {
        Self {
            selected_text: 21,
            previous_text: 21,
            animation: -1,
            incoming_x: 0,
            outgoing_x: MENU_CENTER_X,
        }
    }

    fn items(save_available: bool) -> &'static [usize] {
        if save_available {
            &MAIN_MENU_WITH_LOAD
        } else {
            &MAIN_MENU_WITHOUT_LOAD
        }
    }

    pub fn selected_index(&self, save_available: bool) -> usize {
        Self::items(save_available)
            .iter()
            .position(|&text| text == self.selected_text)
            .unwrap_or(1)
    }

    pub fn select_index(&mut self, selected: usize, save_available: bool) {
        let items = Self::items(save_available);
        if let Some(&text) = items.get(selected) {
            self.selected_text = text;
            self.previous_text = text;
        }
    }

    /// `moveNext`, first selectable index 1 preserved (the recovered menu
    /// never reaches "Continue" by navigation).
    pub fn move_next(&mut self, save_available: bool) {
        if self.animation == 2 {
            return;
        }
        let items = Self::items(save_available);
        let selected = self.selected_index(save_available);
        self.previous_text = self.selected_text;
        if selected == items.len() - 1 {
            self.selected_text = items[1];
        } else {
            self.selected_text = items[selected + 1];
        }
        if self.animation == 1 {
            std::mem::swap(&mut self.outgoing_x, &mut self.incoming_x);
        } else {
            self.incoming_x = WIDTH + self.outgoing_x;
        }
        self.animation = 2;
    }

    /// `movePrevious`.
    pub fn move_previous(&mut self, save_available: bool) {
        if self.animation == 1 {
            return;
        }
        let items = Self::items(save_available);
        let selected = self.selected_index(save_available);
        self.previous_text = self.selected_text;
        if selected == 1 {
            self.selected_text = items[items.len() - 1];
        } else {
            self.selected_text = items[selected - 1];
        }
        if self.animation == 2 {
            std::mem::swap(&mut self.outgoing_x, &mut self.incoming_x);
        } else {
            self.incoming_x = -WIDTH + self.outgoing_x;
        }
        self.animation = 1;
    }

    /// The action bound to the current selection.
    pub fn selected_action(&self, save_available: bool) -> MenuEntryAction {
        match self.selected_text {
            21 => MenuEntryAction::NewGame,
            22 if save_available => MenuEntryAction::LoadSave,
            23 => MenuEntryAction::Settings,
            24 => MenuEntryAction::Help,
            25 => MenuEntryAction::About,
            _ => MenuEntryAction::Unsupported,
        }
    }

    /// One paint (`render`): stable frame or a 20-pixel slide step.
    pub fn render(&mut self, surface: &mut Surface, pack: &ChromePack, save_available: bool) {
        let items = Self::items(save_available);
        if !items.contains(&self.selected_text) {
            self.selected_text = 21;
        }
        if !items.contains(&self.previous_text) {
            self.previous_text = self.selected_text;
        }
        let font = pack.font(0);
        match self.animation {
            2 | 1 => {
                let step = if self.animation == 2 { -20 } else { 20 };
                self.incoming_x += step;
                self.outgoing_x += step;
                // `renderForward` / `renderBackward` repaint only inside the
                // strip clip below and leave every other pixel to the
                // device's retained canvas, which still holds the frame
                // `renderStable` drew. The shared surface is cleared once
                // per host frame, so that retained background is restored
                // here first — the same two calls `renderStable` makes,
                // producing the same pixels the device shows.
                surface.set_color(0);
                surface.fill_rect(0, 0, WIDTH, HEIGHT);
                if let Some(image) = pack.image(2) {
                    surface.draw_image(image, WIDTH >> 1, HEIGHT >> 1, 3);
                }
                surface.set_clip(
                    0,
                    MENU_TRANSITION_CLIP_TOP_Y,
                    WIDTH,
                    MENU_TRANSITION_CLIP_HEIGHT,
                );
                if let Some(image) = pack.image(2) {
                    surface.draw_image(image, WIDTH >> 1, HEIGHT >> 1, 3);
                }
                draw_text(
                    surface,
                    &pack.data.text,
                    font,
                    self.selected_text,
                    self.incoming_x,
                    MENU_BASELINE_Y,
                    9,
                );
                draw_text(
                    surface,
                    &pack.data.text,
                    font,
                    self.previous_text,
                    self.outgoing_x,
                    MENU_BASELINE_Y,
                    9,
                );
                surface.set_clip(0, 0, WIDTH, HEIGHT);
                let done = if self.animation == 2 {
                    self.incoming_x < MENU_CENTER_X
                } else {
                    self.incoming_x > MENU_CENTER_X
                };
                if done {
                    self.outgoing_x = MENU_CENTER_X;
                    self.animation = -1;
                }
            }
            _ => {
                surface.set_color(0);
                surface.fill_rect(0, 0, WIDTH, HEIGHT);
                if let Some(image) = pack.image(2) {
                    surface.draw_image(image, WIDTH >> 1, HEIGHT >> 1, 3);
                }
                draw_text(
                    surface,
                    &pack.data.text,
                    font,
                    self.selected_text,
                    MENU_CENTER_X,
                    MENU_BASELINE_Y,
                    9,
                );
            }
        }
    }
}

impl Default for MainMenuChrome {
    fn default() -> Self {
        Self::new()
    }
}

/// `Hud.initializeOpeningNarrative` + `drawOpeningNarrative`, the
/// bytecode-proven fixed arithmetic: 115-pixel wrap, a 3-second head start,
/// a 6-second hold, then `(lines - 1) * 2000` ms of scroll from y 45 inside
/// the 38/45/115/130 clip.
#[derive(Debug, Clone)]
pub struct OpeningNarrative {
    started_at: i64,
    pub finished: bool,
}

impl OpeningNarrative {
    pub fn begin(wall_now: i64) -> Self {
        Self {
            // `openingNarrativeStartedAt = now - 3000`.
            started_at: wall_now - 3_000,
            finished: false,
        }
    }

    /// Draws one narrative frame; returns `true` once the scroll has run out
    /// (`openingNarrativeFinished`).
    pub fn render(
        &mut self,
        surface: &mut Surface,
        pack: &ChromePack,
        gameplay: Option<&GameplayState>,
        wall_now: i64,
    ) -> bool {
        let font = pack.font(0);
        let lines = wrap_text(
            &pack.data.text,
            font,
            text_id::PERIMETER_IS_LEFT_BEHIND,
            115,
        );
        let scroll_duration = (lines.len() as i32 - 1) * 2_000;
        let total_height = lines.len() as i32 * font.height();
        let mut top = 45;
        let mut elapsed = (wall_now - self.started_at) as i32;
        let mut scrolling = false;
        if elapsed >= 6_000 {
            elapsed -= 6_000;
            scrolling = true;
        }
        if scrolling {
            if elapsed > scroll_duration {
                // `openingNarrativeFinished`: the scroll ran out. Keep
                // painting the frame (the text has left the clip) until the
                // engine consumes the dismissal.
                self.finished = true;
            }
            top = 45 - ((total_height * elapsed) / scroll_duration.max(1));
        }
        surface.set_color(0);
        surface.fill_rect(0, 0, WIDTH, HEIGHT);
        draw_composite(surface, pack, composite_id::CONTENT_FRAME, 0, 0);
        surface.set_clip(38, 45, 115, 130);
        draw_wrapped_text(
            surface,
            &pack.data.text,
            font,
            text_id::PERIMETER_IS_LEFT_BEHIND,
            38,
            top,
            0,
            &lines,
            0,
            -1,
        );
        surface.set_clip(0, 0, WIDTH, HEIGHT);
        // `Hud.render`'s OPENING_NARRATIVE arm: the skip soft key.
        if let Some(gameplay) = gameplay {
            hud::draw_soft_keys(surface, pack, gameplay, 0, 1, text_id::SKIP as i32, true);
        }
        self.finished
    }
}

/// Which list the in-game menu shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListContext {
    PauseMenu,
    Journal,
}

/// What one confirmed pause-list row asks the host/flow to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListEntryAction {
    Resume,
    ToMainMenu,
    SaveGame,
    LoadGame,
    OpenSettings,
    OpenMap,
    OpenJournal,
    /// Row 3: `showScreen(inventoryController, 3)` — the equipment screen.
    OpenInventory,
    /// Row 4: `showScreen(inventoryController, 5)` — the character screen.
    OpenCharacter,
    None,
}

/// `ListMenuScreen` over `FramedScreen`: the in-game pause menu and journal.
#[derive(Debug, Clone)]
pub struct ListChrome {
    pub context: ListContext,
    pub selected: usize,
    entered_at: i64,
    /// Modern destructive-navigation guard. This belongs to the concrete
    /// pause-menu instance: child windows restore it, while opening the pause
    /// menu again creates a fresh unsaved visit.
    saved_this_visit: bool,
}

/// Keeps one selected row inside a clipped list viewport. The row positions
/// are content-local and may include wrapped-text expansion, so the same
/// widget rule serves the fixed pause list and the variable-height journal.
fn selected_row_scroll_offset(
    selected: usize,
    row_layout: &[(i32, i32)],
    viewport_height: i32,
) -> i32 {
    let Some(&(top, height)) = row_layout.get(selected) else {
        return 0;
    };
    let bottom = top + height.max(1);
    if bottom > viewport_height {
        viewport_height - bottom
    } else if top < 0 {
        -top
    } else {
        0
    }
}

/// One scrollbar model for every framed scrolling surface. Selection lists
/// describe their actual elements; information pages describe their wrapped
/// line steps. Callers never provide an unrelated viewport offset as a list
/// cursor, so the thumb and the highlighted row cannot drift apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FramedScrollbar {
    step_extent: i32,
    content_extent: i32,
    position_range: i32,
    position: i32,
}

impl FramedScrollbar {
    fn for_elements(selected: usize, element_count: usize) -> Self {
        let element_count = i32::try_from(element_count).unwrap_or(i32::MAX);
        Self {
            step_extent: 1,
            content_extent: element_count,
            position_range: element_count.saturating_sub(1),
            position: i32::try_from(selected).unwrap_or(i32::MAX),
        }
    }

    fn for_wrapped_lines(
        line_height: i32,
        line_count: i32,
        viewport_height: i32,
        scrolled_pixels: i32,
    ) -> Self {
        let overflow_height = ((line_count + 1) * line_height) - viewport_height;
        Self {
            step_extent: line_height,
            content_extent: overflow_height,
            position_range: overflow_height,
            position: scrolled_pixels,
        }
    }

    fn thumb(self) -> Option<(i32, i32)> {
        if self.step_extent <= 0 || self.content_extent <= 0 || self.position_range <= 0 {
            return None;
        }
        let thumb_height = ((SCROLLBAR_TRACK_HEIGHT * self.step_extent) / self.content_extent)
            .clamp(1, SCROLLBAR_TRACK_HEIGHT);
        let position = self.position.clamp(0, self.position_range);
        let mut thumb_offset =
            ((SCROLLBAR_TRACK_HEIGHT - thumb_height) * position) / self.position_range;
        if self.position_range - position < self.step_extent {
            thumb_offset = SCROLLBAR_TRACK_HEIGHT - thumb_height;
        }
        Some((thumb_offset, thumb_height))
    }

    fn draw(self, surface: &mut Surface, pack: &ChromePack) {
        let track_x = CONTENT_X + CONTENT_WIDTH + 10;
        let track_y = composite_part_bounds(pack, composite_id::CONTENT_FRAME, 4, 0)[1] + 5;
        surface.set_color(8_421_504);
        surface.draw_rect(track_x, track_y, 5, SCROLLBAR_TRACK_HEIGHT);
        if let Some((thumb_offset, thumb_height)) = self.thumb() {
            surface.fill_rect(track_x, track_y + thumb_offset, 5, thumb_height);
        }
    }
}

impl ListChrome {
    pub fn pause_menu(wall_now: i64) -> Self {
        Self {
            context: ListContext::PauseMenu,
            selected: 0,
            entered_at: wall_now,
            saved_this_visit: false,
        }
    }

    pub fn journal(wall_now: i64) -> Self {
        Self {
            context: ListContext::Journal,
            selected: 0,
            entered_at: wall_now,
            saved_this_visit: false,
        }
    }

    /// The journal rows: `rebuildAvailableMapLocations` — unlocked locations
    /// in mission order, ledger slots 354+.
    fn journal_items(snapshot: &stalker_engine::GameSnapshot) -> Vec<usize> {
        let mut items = Vec::new();
        for location in 1..17 {
            let name = stalker_engine::locations::location_name(location);
            let available = snapshot.unlocked_locations.contains(&name)
                && !snapshot.closed_locations.contains(&name);
            if !available {
                continue;
            }
            if let Some(order) = MAP_LOCATION_ORDER
                .iter()
                .position(|&entry| i32::from(entry) == location)
            {
                items.push(354 + order);
            }
        }
        items
    }

    fn item_count(&self, snapshot: &stalker_engine::GameSnapshot, save_available: bool) -> usize {
        match self.context {
            ListContext::PauseMenu => visible_pause_menu_rows(save_available).count(),
            ListContext::Journal => Self::journal_items(snapshot).len(),
        }
    }

    /// `keyPressed` UP, wrapping through every visible row.
    pub fn move_up(&mut self, snapshot: &stalker_engine::GameSnapshot, save_available: bool) {
        let count = self.item_count(snapshot, save_available);
        if count == 0 {
            return;
        }
        if self.selected != 0 {
            self.selected -= 1;
        } else {
            self.selected = count - 1;
        }
    }

    /// `keyPressed` DOWN, wrapping through every visible row.
    pub fn move_down(&mut self, snapshot: &stalker_engine::GameSnapshot, save_available: bool) {
        let count = self.item_count(snapshot, save_available);
        if count == 0 {
            return;
        }
        if self.selected != count - 1 {
            self.selected += 1;
        } else {
            self.selected = 0;
        }
    }

    /// The recovered fire action of the current row.
    pub fn confirm(
        &self,
        snapshot: &stalker_engine::GameSnapshot,
        save_available: bool,
        save_allowed: bool,
    ) -> ListEntryAction {
        match self.context {
            ListContext::Journal => ListEntryAction::None,
            ListContext::PauseMenu => visible_pause_menu_rows(save_available)
                .nth(self.selected)
                .filter(|row| row.enabled(snapshot, save_available, save_allowed))
                .map_or(ListEntryAction::None, |row| match row {
                    PauseMenuRow::Resume => ListEntryAction::Resume,
                    PauseMenuRow::ToMainMenu => ListEntryAction::ToMainMenu,
                    PauseMenuRow::SaveGame => ListEntryAction::SaveGame,
                    PauseMenuRow::LoadGame => ListEntryAction::LoadGame,
                    PauseMenuRow::Settings => ListEntryAction::OpenSettings,
                    PauseMenuRow::Inventory => ListEntryAction::OpenInventory,
                    PauseMenuRow::Character => ListEntryAction::OpenCharacter,
                    PauseMenuRow::Map => ListEntryAction::OpenMap,
                    PauseMenuRow::Journal => ListEntryAction::OpenJournal,
                }),
        }
    }

    /// `FramedScreen.render` + the list rows and animated cursor.
    pub fn render(
        &self,
        surface: &mut Surface,
        pack: &ChromePack,
        snapshot: &stalker_engine::GameSnapshot,
        save_available: bool,
        save_allowed: bool,
        wall_now: i64,
    ) {
        surface.reset_clip();
        surface.set_color(0);
        surface.fill_rect(0, 0, WIDTH, HEIGHT);
        draw_composite(surface, pack, composite_id::CONTENT_FRAME, 0, 0);
        // Chrome anchor centers from the DIALOG_FRAME parts, as
        // `readSpriteTables` derives them.
        let primary = composite_part_bounds(pack, composite_id::DIALOG_FRAME, 2, 9);
        let tertiary = composite_part_bounds(pack, composite_id::DIALOG_FRAME, 3, 0);
        let secondary = composite_part_bounds(pack, composite_id::DIALOG_FRAME, 4, 0);
        let font0 = pack.font(0);
        let (title, secondary_prompt, primary_prompt) = match self.context {
            // MENU_37 title, BLANK left, SELECT_10 right.
            ListContext::PauseMenu => (37usize, 0usize, 10usize),
            // MAGAZINE_367 title, BLANK left, BACK_6 right.
            ListContext::Journal => (367, 0, 6),
        };
        draw_text(
            surface,
            &pack.data.text,
            font0,
            title,
            primary[0] + primary[2] / 2,
            primary[1] + primary[3] / 2,
            9,
        );
        draw_text(
            surface,
            &pack.data.text,
            font0,
            secondary_prompt,
            secondary[0] + secondary[2] / 2,
            tertiary[1] + tertiary[3] / 2,
            5,
        );
        draw_text(
            surface,
            &pack.data.text,
            font0,
            primary_prompt,
            tertiary[0] + tertiary[2] / 2,
            tertiary[1] + tertiary[3] / 2,
            5,
        );
        let list_text_x = composite_part_x(pack, composite_id::LIST_FRAME, 0);
        surface.set_clip(CONTENT_X, CONTENT_Y, CONTENT_WIDTH, CONTENT_HEIGHT);
        let journal_items = if self.context == ListContext::Journal {
            Self::journal_items(snapshot)
        } else {
            Vec::new()
        };
        let row_layout = match self.context {
            ListContext::PauseMenu => (0..visible_pause_menu_rows(save_available).count())
                .map(|index| (LIST_ROW_HEIGHT * index as i32, LIST_ROW_HEIGHT))
                .collect::<Vec<_>>(),
            ListContext::Journal => {
                let mut extra = 0;
                journal_items
                    .iter()
                    .enumerate()
                    .map(|(index, &item)| {
                        let lines = wrap_text(&pack.data.text, font0, item, 80);
                        let top = LIST_ROW_HEIGHT * index as i32 + extra;
                        let height = (font0.height() * lines.len() as i32).max(LIST_ROW_HEIGHT);
                        extra += font0.height() * (lines.len() as i32 - 1);
                        (top, height)
                    })
                    .collect()
            }
        };
        let scroll_offset_y =
            selected_row_scroll_offset(self.selected, &row_layout, CONTENT_HEIGHT);
        let mut cursor_extra_y = 0;
        match self.context {
            ListContext::PauseMenu => {
                for (index, row) in visible_pause_menu_rows(save_available).enumerate() {
                    let style = usize::from(!row.enabled(snapshot, save_available, save_allowed));
                    let x = list_text_x + 2;
                    let y = CONTENT_Y + scroll_offset_y + (LIST_ROW_HEIGHT * index as i32) + 3;
                    if let Some(item) = row.legacy_text_id() {
                        draw_text(surface, &pack.data.text, pack.font(style), item, x, y, 0);
                    } else if let Some(language) = pack.language() {
                        let label = match row {
                            PauseMenuRow::SaveGame => &language.saves.save_game,
                            PauseMenuRow::LoadGame => &language.saves.load_game,
                            _ => unreachable!("legacy rows returned their text id"),
                        };
                        if let Ok(glyphs) = pack.encode(label) {
                            draw_glyph_run(surface, pack.font(style), &glyphs, x, y, 0);
                        }
                    } else {
                        // A raw research JAR carries no language manifest.
                        // Its own SAVING_36 / LOADING_22 slots are the only
                        // locale-correct fallback available; shipped play
                        // trees use the symmetrical authored labels above.
                        let fallback = match row {
                            PauseMenuRow::SaveGame => 36,
                            PauseMenuRow::LoadGame => 22,
                            _ => unreachable!("legacy rows returned their text id"),
                        };
                        draw_text(
                            surface,
                            &pack.data.text,
                            pack.font(style),
                            fallback,
                            x,
                            y,
                            0,
                        );
                    }
                }
            }
            ListContext::Journal => {
                let mut extra = 0;
                for (index, &item) in journal_items.iter().enumerate() {
                    let lines = wrap_text(&pack.data.text, font0, item, 80);
                    if index == self.selected {
                        cursor_extra_y = extra;
                    }
                    draw_wrapped_text(
                        surface,
                        &pack.data.text,
                        font0,
                        item,
                        list_text_x + 2,
                        CONTENT_Y + scroll_offset_y + (LIST_ROW_HEIGHT * index as i32) + 3 + extra,
                        0,
                        &lines,
                        0,
                        -1,
                    );
                    extra += font0.height() * (lines.len() as i32 - 1);
                }
            }
        }
        // `renderSelectionCursor`: sprite frames 131..=137 on a 100 ms clock.
        let frames = sprite_id::LIST_CURSOR_LAST - sprite_id::LIST_CURSOR_FIRST + 1;
        let frame = (((wall_now - self.entered_at) / 100).max(0) as i32) % frames;
        let cursor_width = crate::sprites::sprite_width(pack, sprite_id::LIST_CURSOR_FIRST);
        draw_sprite(
            surface,
            pack,
            sprite_id::LIST_CURSOR_FIRST + frame,
            (list_text_x - 2) - (cursor_width >> 1),
            CONTENT_Y
                + scroll_offset_y
                + (self.selected as i32 * LIST_ROW_HEIGHT)
                + 3
                + cursor_extra_y,
            17,
        );
        surface.reset_clip();
        FramedScrollbar::for_elements(self.selected, row_layout.len()).draw(surface, pack);
    }
}

/// `SettingsScreen`: the settings list over the framed base. Sound, host
/// fullscreen, and the modern language selector are value rows. Browser hosts
/// may append save-transfer actions directly after them. The recovered
/// vibration state and pipeline remain live but is intentionally not exposed
/// until a touch-capable host gives the option a useful audience.
#[derive(Debug, Clone)]
pub struct SettingsChrome {
    pub selected: usize,
    entered_at: i64,
    context: SettingsContext,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsRowKind {
    Toggle {
        setting: usize,
        recovered_label_slot: Option<usize>,
    },
    Fullscreen,
    Language,
    /// Opens the gameplay subwindow. The rules a player tunes live there
    /// rather than beside the device options, which also keeps either list
    /// inside the recovered content window without a scrolling viewport.
    Gameplay,
    UploadSave,
    DownloadSave,
}

/// Which settings list a [`SettingsChrome`] is showing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsContext {
    /// The device and content options the recovered screen owns.
    Device,
    /// The modern gameplay rules, reached through the Gameplay row.
    Gameplay,
}

/// The settings rows' single order and behavior definition.
///
/// Slot 42 is retained as a fallback for opening an unlabelled raw research
/// pack. Slot 43 and its authored Vibra label remain in the content and can be
/// put back into this table if touch controls make the option useful again.
const SETTINGS_ROWS: [SettingsRowKind; 6] = [
    SettingsRowKind::Fullscreen,
    SettingsRowKind::Toggle {
        setting: 0,
        recovered_label_slot: Some(42),
    },
    SettingsRowKind::Language,
    SettingsRowKind::Gameplay,
    SettingsRowKind::UploadSave,
    SettingsRowKind::DownloadSave,
];

/// The gameplay subwindow's rows: the modern rules a player tunes.
const GAMEPLAY_SETTINGS_ROWS: [SettingsRowKind; 4] = [
    SettingsRowKind::Toggle {
        setting: 2,
        recovered_label_slot: None,
    },
    SettingsRowKind::Toggle {
        setting: 3,
        recovered_label_slot: None,
    },
    SettingsRowKind::Toggle {
        setting: 4,
        recovered_label_slot: None,
    },
    SettingsRowKind::Toggle {
        setting: 5,
        recovered_label_slot: None,
    },
];

/// Where the language row sits when there is one.
///
/// Whether there *is* one is not a constant: the row exists only when the
/// content offers more than one language to cycle between, which is a fact
/// about the tree rather than about this file. See
/// [`PlayChrome::language_row`].
pub const LANGUAGE_ROW_INDEX: usize = 2;

fn visible_settings_rows(
    language_row: bool,
    save_transfer: bool,
) -> impl Iterator<Item = SettingsRowKind> {
    visible_settings_rows_in(SettingsContext::Device, language_row, save_transfer)
}

fn visible_settings_rows_in(
    context: SettingsContext,
    language_row: bool,
    save_transfer: bool,
) -> impl Iterator<Item = SettingsRowKind> {
    let rows: &'static [SettingsRowKind] = match context {
        SettingsContext::Device => &SETTINGS_ROWS,
        SettingsContext::Gameplay => &GAMEPLAY_SETTINGS_ROWS,
    };
    rows.iter().copied().filter(move |row| {
        (language_row || *row != SettingsRowKind::Language)
            && (save_transfer
                || !matches!(
                    row,
                    SettingsRowKind::UploadSave | SettingsRowKind::DownloadSave
                ))
    })
}

fn settings_row_y(index: usize) -> i32 {
    CONTENT_Y + (LIST_ROW_HEIGHT * index as i32) + 3
}

impl SettingsChrome {
    pub fn open(wall_now: i64) -> Self {
        Self {
            selected: 0,
            entered_at: wall_now,
            context: SettingsContext::Device,
        }
    }

    /// The gameplay subwindow, opened from the Gameplay row.
    pub fn open_gameplay(wall_now: i64) -> Self {
        Self {
            selected: 0,
            entered_at: wall_now,
            context: SettingsContext::Gameplay,
        }
    }

    pub fn context(&self) -> SettingsContext {
        self.context
    }

    /// `FramedScreen.render` (settings kind) + the visible rows, the recovered
    /// on/off glyph, and the animated cursor. `values` retain sound, the
    /// recovered hidden vibration bit, and the modern aim-assist setting.
    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &self,
        surface: &mut Surface,
        pack: &ChromePack,
        values: [i8; 6],
        fullscreen: bool,
        language_row: bool,
        save_transfer: bool,
        save_available: bool,
        wall_now: i64,
    ) {
        surface.reset_clip();
        surface.set_color(0);
        surface.fill_rect(0, 0, WIDTH, HEIGHT);
        draw_composite(surface, pack, composite_id::CONTENT_FRAME, 0, 0);
        // The settings/save-slot row marker `FramedScreen.render` stamps.
        draw_sprite(surface, pack, sprite_id::SETTINGS_ROW_MARKER, 2, 187, 20);
        let primary = composite_part_bounds(pack, composite_id::DIALOG_FRAME, 2, 9);
        let tertiary = composite_part_bounds(pack, composite_id::DIALOG_FRAME, 3, 0);
        let secondary = composite_part_bounds(pack, composite_id::DIALOG_FRAME, 4, 0);
        let font0 = pack.font(0);
        // Title SETTINGS_23, left soft BACK_6, right soft SELECT_10. The
        // gameplay subwindow names itself instead, in the active language;
        // without a tree it keeps the recovered settings title.
        let gameplay_title = (self.context == SettingsContext::Gameplay)
            .then(|| {
                pack.language()
                    .and_then(|language| pack.encode(&language.settings.gameplay).ok())
            })
            .flatten();
        if let Some(title) = gameplay_title {
            draw_glyph_run(
                surface,
                font0,
                &title,
                primary[0] + primary[2] / 2,
                primary[1] + primary[3] / 2,
                9,
            );
        } else {
            draw_text(
                surface,
                &pack.data.text,
                font0,
                23,
                primary[0] + primary[2] / 2,
                primary[1] + primary[3] / 2,
                9,
            );
        }
        draw_text(
            surface,
            &pack.data.text,
            font0,
            6,
            secondary[0] + secondary[2] / 2,
            tertiary[1] + tertiary[3] / 2,
            5,
        );
        draw_text(
            surface,
            &pack.data.text,
            font0,
            10,
            tertiary[0] + tertiary[2] / 2,
            tertiary[1] + tertiary[3] / 2,
            5,
        );
        let list_text_x = composite_part_x(pack, composite_id::LIST_FRAME, 0);
        surface.set_clip(CONTENT_X, CONTENT_Y, CONTENT_WIDTH, CONTENT_HEIGHT);
        let rows =
            visible_settings_rows_in(self.context, language_row, save_transfer).collect::<Vec<_>>();
        for (index, &row) in rows.iter().enumerate() {
            let row_y = settings_row_y(index);
            let language = pack.language();
            let label = language.map(|language| match row {
                SettingsRowKind::Toggle { setting: 0, .. } => language.settings.sound.as_str(),
                SettingsRowKind::Toggle { setting: 1, .. } => language.settings.vibration.as_str(),
                SettingsRowKind::Toggle { setting: 2, .. } => language.settings.aim_assist.as_str(),
                SettingsRowKind::Toggle { setting: 3, .. } => {
                    language.settings.auto_reload.as_str()
                }
                SettingsRowKind::Toggle { setting: 4, .. } => language.settings.recoil.as_str(),
                SettingsRowKind::Toggle { setting: 5, .. } => {
                    language.settings.auto_pickup.as_str()
                }
                SettingsRowKind::Gameplay => language.settings.gameplay.as_str(),
                SettingsRowKind::Fullscreen => language.settings.fullscreen.as_str(),
                SettingsRowKind::Language => language.settings.language.as_str(),
                SettingsRowKind::UploadSave => language.saves.upload_save.as_str(),
                SettingsRowKind::DownloadSave => language.saves.download_save.as_str(),
                // A toggle whose label is not wired draws unlabelled rather
                // than aborting: on wasm a panic is an abort, and an aborted
                // frame leaves this host's `RefCell` borrows held, so one
                // missing arm would brick the running game.
                SettingsRowKind::Toggle { .. } => "",
            });
            if let Some(label) = label {
                if let Ok(glyphs) = pack.encode(label) {
                    let style =
                        usize::from(row == SettingsRowKind::DownloadSave && !save_available);
                    draw_glyph_run(
                        surface,
                        pack.font(style),
                        &glyphs,
                        list_text_x + 2,
                        row_y,
                        0,
                    );
                }
            } else if let SettingsRowKind::Toggle {
                recovered_label_slot: Some(recovered_label_slot),
                ..
            } = row
            {
                draw_text(
                    surface,
                    &pack.data.text,
                    font0,
                    recovered_label_slot,
                    list_text_x + 2,
                    row_y,
                    0,
                );
            }

            match row {
                // `SettingsScreen.renderItemRow`: the on/off glyph at the
                // content's right edge, font 1, anchor 2.
                SettingsRowKind::Toggle { setting, .. } => {
                    let value = values.get(setting).copied().unwrap_or(0);
                    if value != -1 {
                        draw_text(
                            surface,
                            &pack.data.text,
                            pack.font(1),
                            if value == 0 { 62 } else { 61 },
                            CONTENT_X + CONTENT_WIDTH,
                            row_y,
                            2,
                        );
                    }
                }
                SettingsRowKind::Fullscreen => {
                    draw_text(
                        surface,
                        &pack.data.text,
                        pack.font(1),
                        if fullscreen { 61 } else { 62 },
                        CONTENT_X + CONTENT_WIDTH,
                        row_y,
                        2,
                    );
                }
                SettingsRowKind::Language => {
                    if let Some(code) =
                        language.and_then(|language| pack.encode(&language.code).ok())
                    {
                        draw_glyph_run(
                            surface,
                            pack.font(1),
                            &code,
                            CONTENT_X + CONTENT_WIDTH,
                            row_y,
                            2,
                        );
                    }
                }
                SettingsRowKind::Gameplay
                | SettingsRowKind::UploadSave
                | SettingsRowKind::DownloadSave => {}
            }
        }
        // `renderSelectionCursor`: sprite frames 131..=137 on a 100 ms clock.
        let frames = sprite_id::LIST_CURSOR_LAST - sprite_id::LIST_CURSOR_FIRST + 1;
        let frame = (((wall_now - self.entered_at) / 100).max(0) as i32) % frames;
        let cursor_width = crate::sprites::sprite_width(pack, sprite_id::LIST_CURSOR_FIRST);
        if rows.get(self.selected).is_some() {
            draw_sprite(
                surface,
                pack,
                sprite_id::LIST_CURSOR_FIRST + frame,
                (list_text_x - 2) - (cursor_width >> 1),
                settings_row_y(self.selected),
                17,
            );
        }
        surface.reset_clip();
    }
}

/// `InformationScreen` contexts the menu reaches (context 3, "Message", has
/// no recovered caller on this archive).
pub mod information_context {
    pub const HELP: usize = 1;
    pub const ABOUT: usize = 2;
}

/// `creditsLineTextIds` — the eight fixed lines context 2 draws instead of a
/// wrapped record.
const CREDITS_LINE_TEXT_IDS: [usize; 8] = [392, 393, 379, 380, 381, 382, 383, 384];

/// `InformationScreen.promptTextIdsByRoleAndContext` rows 0 (title) and 3
/// (body) for the reachable contexts; the secondary prompt is blank and the
/// primary prompt is MENU_1 for every context.
fn information_title_and_body(context: usize) -> (usize, usize) {
    match context {
        information_context::HELP => (24, 30),
        information_context::ABOUT => (25, 31),
        _ => (0, 0),
    }
}

#[derive(Debug, Clone, Copy)]
enum HelpAction {
    Aim,
    Fire,
    Menu,
    Action,
    Reload,
    FirstAid,
    ReturnThroughDoor,
    Pause,
    Fullscreen,
    PdaMap,
    Zoom,
}

impl HelpAction {
    fn description(self, labels: &stalker_content::HelpLabels) -> &str {
        match self {
            Self::Aim => &labels.aim,
            Self::Fire => &labels.fire,
            Self::Menu => &labels.menu,
            Self::Action => &labels.action,
            Self::Reload => &labels.reload,
            Self::FirstAid => &labels.first_aid,
            Self::ReturnThroughDoor => &labels.return_through_door,
            Self::Pause => &labels.pause,
            Self::Fullscreen => &labels.fullscreen,
            Self::PdaMap => &labels.pda_map,
            Self::Zoom => &labels.zoom,
        }
    }
}

/// The primary PC bindings shown by Help. Compatibility aliases such as the
/// old number keys and F1/F2 remain accepted by the hosts but do not belong in
/// the concise desktop instructions.
const HELP_BINDINGS: [(&str, HelpAction); 11] = [
    ("wasd / arrows", HelpAction::Aim),
    ("space / enter", HelpAction::Fire),
    ("q / esc", HelpAction::Menu),
    ("e", HelpAction::Action),
    ("z", HelpAction::PdaMap),
    ("r", HelpAction::Reload),
    ("c", HelpAction::Zoom),
    ("t", HelpAction::FirstAid),
    ("x", HelpAction::ReturnThroughDoor),
    ("p", HelpAction::Pause),
    ("f / f11", HelpAction::Fullscreen),
];

const HELP_TEXT_X: i32 = CONTENT_X + 5;
const HELP_TEXT_WIDTH: i32 = CONTENT_WIDTH - 10;
const HELP_CONTINUATION_INDENT: i32 = 7;

/// Wraps words into a narrow first line and full-width continuation lines.
/// Keeping this on authored strings, before encoding, means a translated
/// description can never split in the middle of a glyph.
fn wrap_help_description(
    pack: &ChromePack,
    description: &str,
    first_width: i32,
    continuation_width: i32,
) -> Vec<Vec<i8>> {
    let font = pack.font(1);
    let mut lines: Vec<Vec<i8>> = Vec::new();
    let mut current = String::new();
    for word in description.split_whitespace() {
        let candidate = if current.is_empty() {
            word.to_owned()
        } else {
            format!("{current} {word}")
        };
        let Ok(candidate_glyphs) = pack.encode(&candidate) else {
            continue;
        };
        let width = if lines.is_empty() {
            first_width
        } else {
            continuation_width
        };
        if current.is_empty()
            && lines.is_empty()
            && measure_glyphs(font, &candidate_glyphs) > first_width
        {
            // The key and separator can leave less room than one translated
            // word needs. Reserve their first line and start the description
            // on the hanging continuation line; forcing the word beside the
            // key clips its final glyph at the content window's right edge.
            lines.push(Vec::new());
            current = word.to_owned();
            continue;
        }
        if !current.is_empty() && measure_glyphs(font, &candidate_glyphs) > width {
            if let Ok(glyphs) = pack.encode(&current) {
                lines.push(glyphs);
            }
            current = word.to_owned();
        } else {
            current = candidate;
        }
    }
    if !current.is_empty() {
        if let Ok(glyphs) = pack.encode(&current) {
            lines.push(glyphs);
        }
    }
    lines
}

/// `InformationScreen` — the help page's scrolling body and the About
/// credits, over the framed chrome.
#[derive(Debug, Clone)]
pub struct InformationChrome {
    /// `FramedScreen.selectedContext`: 1 help, 2 about.
    pub context: usize,
    /// `textTopY`, reset to the content top on activation.
    text_top_y: i32,
    /// `wrappedLineCount` — zero until the first paint, so scrolling down
    /// before a paint is inert, exactly as the original field behaves.
    wrapped_line_count: i32,
}

impl InformationChrome {
    /// `activate(byte)`.
    pub fn open(context: usize) -> Self {
        Self {
            context,
            text_top_y: CONTENT_Y,
            wrapped_line_count: 0,
        }
    }

    /// `keyPressed(int)` UP/DOWN: one line each, asymmetrically bounded —
    /// up stops once the text is back at the top, down once the last line
    /// has passed the content bottom. Returns `true` for the right soft key
    /// (the MENU_1 route back to the menu with music).
    pub fn key_pressed(&mut self, input: ChromeInput, pack: &ChromePack) -> bool {
        let line_height = pack.font(1).height();
        match input {
            ChromeInput::Up => {
                if self.text_top_y < CONTENT_Y {
                    self.text_top_y += line_height;
                }
                false
            }
            ChromeInput::Down => {
                if self.text_top_y + (self.wrapped_line_count * line_height)
                    > CONTENT_Y + CONTENT_HEIGHT
                {
                    self.text_top_y -= line_height;
                }
                false
            }
            ChromeInput::SoftRight => true,
            _ => false,
        }
    }

    /// `FramedScreen.render` (content frame, title, blank/MENU prompts) plus
    /// the wrapped body and scrollbar — or, for context 2, the eight credits
    /// lines, which return **before** the scrollbar.
    pub fn render(&mut self, surface: &mut Surface, pack: &ChromePack) {
        surface.reset_clip();
        surface.set_color(0);
        surface.fill_rect(0, 0, WIDTH, HEIGHT);
        draw_composite(surface, pack, composite_id::CONTENT_FRAME, 0, 0);
        let primary = composite_part_bounds(pack, composite_id::DIALOG_FRAME, 2, 9);
        let tertiary = composite_part_bounds(pack, composite_id::DIALOG_FRAME, 3, 0);
        let secondary = composite_part_bounds(pack, composite_id::DIALOG_FRAME, 4, 0);
        let font0 = pack.font(0);
        let (title, body) = information_title_and_body(self.context);
        draw_text(
            surface,
            &pack.data.text,
            font0,
            title,
            primary[0] + primary[2] / 2,
            primary[1] + primary[3] / 2,
            9,
        );
        // The secondary prompt is BLANK_0; the primary prompt is MENU_1.
        draw_text(
            surface,
            &pack.data.text,
            font0,
            0,
            secondary[0] + secondary[2] / 2,
            tertiary[1] + tertiary[3] / 2,
            5,
        );
        draw_text(
            surface,
            &pack.data.text,
            font0,
            1,
            tertiary[0] + tertiary[2] / 2,
            tertiary[1] + tertiary[3] / 2,
            5,
        );
        if self.context == information_context::ABOUT {
            self.render_credits(surface, pack);
            return;
        }
        if pack.language().is_some() {
            self.render_keyboard_help(surface, pack);
            return;
        }
        // The wrap width is contentWidth + 15 while the frame is drawn at
        // the plain content bounds, so the body deliberately overhangs the
        // frame by fifteen pixels.
        let font1 = pack.font(1);
        let lines = wrap_text(&pack.data.text, font1, body, CONTENT_WIDTH + 15);
        surface.set_clip(CONTENT_X, CONTENT_Y, CONTENT_WIDTH + 15, CONTENT_HEIGHT);
        self.wrapped_line_count = lines.len() as i32;
        draw_wrapped_text(
            surface,
            &pack.data.text,
            font1,
            body,
            CONTENT_X + 5,
            self.text_top_y,
            0,
            &lines,
            0,
            -1,
        );
        surface.set_clip(0, 0, WIDTH, HEIGHT);
        self.render_scrollbar(surface, pack);
    }

    /// The modern Help page: one shared binding table, with each localized
    /// description wrapped independently. Keys use face 0 (yellow) and prose
    /// uses face 1, so color does not depend on parsing punctuation out of a
    /// translated paragraph.
    fn render_keyboard_help(&mut self, surface: &mut Surface, pack: &ChromePack) {
        let key_font = pack.font(0);
        let text_font = pack.font(1);
        let separator = pack.encode(" - ").unwrap_or_default();
        let separator_width = measure_glyphs(text_font, &separator);
        let mut row = 0;
        surface.set_clip(CONTENT_X, CONTENT_Y, CONTENT_WIDTH, CONTENT_HEIGHT);
        let Some(language) = pack.language() else {
            return;
        };
        for (keys, action) in HELP_BINDINGS {
            let key_glyphs = pack.encode(keys).unwrap_or_default();
            let key_width = measure_glyphs(key_font, &key_glyphs);
            let description = wrap_help_description(
                pack,
                action.description(&language.help),
                (HELP_TEXT_WIDTH - key_width - separator_width).max(1),
                HELP_TEXT_WIDTH - HELP_CONTINUATION_INDENT,
            );
            let line_y = self.text_top_y + row * text_font.height();
            draw_glyph_run(surface, key_font, &key_glyphs, HELP_TEXT_X, line_y, 0);
            draw_glyph_run(
                surface,
                text_font,
                &separator,
                HELP_TEXT_X + key_width,
                line_y,
                0,
            );
            if let Some(first) = description.first() {
                draw_glyph_run(
                    surface,
                    text_font,
                    first,
                    HELP_TEXT_X + key_width + separator_width,
                    line_y,
                    0,
                );
            }
            row += 1;
            for line in description.iter().skip(1) {
                draw_glyph_run(
                    surface,
                    text_font,
                    line,
                    HELP_TEXT_X + HELP_CONTINUATION_INDENT,
                    self.text_top_y + row * text_font.height(),
                    0,
                );
                row += 1;
            }
            // One blank line keeps adjacent bindings visually separate.
            row += 1;
        }
        self.wrapped_line_count = row;
        surface.set_clip(0, 0, WIDTH, HEIGHT);
        self.render_scrollbar(surface, pack);
    }

    /// `renderCredits()` — eight centred lines in font 1.
    fn render_credits(&self, surface: &mut Surface, pack: &ChromePack) {
        let font1 = pack.font(1);
        for (line_index, &line) in CREDITS_LINE_TEXT_IDS.iter().enumerate() {
            draw_text(
                surface,
                &pack.data.text,
                font1,
                line,
                (WIDTH / 2) - (measure_text_with_cell_spacing(&pack.data.text, font1, line) / 2),
                CONTENT_Y + (UI_LINE_HEIGHT * line_index as i32),
                0,
            );
        }
    }

    /// `renderScrollbar()`. The original divides by `overflowHeight`
    /// unguarded — a body whose wrapped height lands exactly on the content
    /// height throws out of the paint after the track has drawn; the port
    /// draws the track and skips the thumb in that (corpus-unreachable)
    /// case instead of panicking.
    fn render_scrollbar(&self, surface: &mut Surface, pack: &ChromePack) {
        let line_height = pack.font(1).height();
        let scrolled = (self.text_top_y - CONTENT_Y).abs();
        FramedScrollbar::for_wrapped_lines(
            line_height,
            self.wrapped_line_count,
            CONTENT_HEIGHT,
            scrolled,
        )
        .draw(surface, pack);
    }
}

/// `ConfirmationDialog.render` for the first-boot ENABLE_SOUND context: the
/// dialog frame, a blank title, NO/YES on the soft keys, the recovered black
/// panel, and the centered question.
fn render_sound_confirm(surface: &mut Surface, pack: &ChromePack) {
    render_confirmation(surface, pack, ConfirmationQuestion::Recovered(34));
}

enum ConfirmationQuestion<'a> {
    Recovered(usize),
    Message(&'a str),
}

fn render_confirmation(
    surface: &mut Surface,
    pack: &ChromePack,
    question: ConfirmationQuestion<'_>,
) {
    surface.reset_clip();
    surface.set_color(0);
    surface.fill_rect(0, 0, WIDTH, HEIGHT);
    draw_composite(surface, pack, composite_id::DIALOG_FRAME, 0, 0);
    let primary = composite_part_bounds(pack, composite_id::DIALOG_FRAME, 2, 9);
    let tertiary = composite_part_bounds(pack, composite_id::DIALOG_FRAME, 3, 0);
    let secondary = composite_part_bounds(pack, composite_id::DIALOG_FRAME, 4, 0);
    let font0 = pack.font(0);
    // Title BLANK_19, left soft NO_4, right soft YES_3.
    draw_text(
        surface,
        &pack.data.text,
        font0,
        19,
        primary[0] + primary[2] / 2,
        primary[1] + primary[3] / 2,
        9,
    );
    draw_text(
        surface,
        &pack.data.text,
        font0,
        4,
        secondary[0] + secondary[2] / 2,
        tertiary[1] + tertiary[3] / 2,
        5,
    );
    draw_text(
        surface,
        &pack.data.text,
        font0,
        3,
        tertiary[0] + tertiary[2] / 2,
        tertiary[1] + tertiary[3] / 2,
        5,
    );
    // The recovered black panel over the middle half.
    surface.set_color(0);
    surface.fill_rect(WIDTH / 4, HEIGHT / 4 - 5, 2 * WIDTH / 4, 2 * HEIGHT / 4 + 5);
    match question {
        // The centered recovered question ENABLE_SOUND_34.
        ConfirmationQuestion::Recovered(text_id) => draw_text(
            surface,
            &pack.data.text,
            font0,
            text_id,
            CONTENT_X + (CONTENT_WIDTH >> 1),
            CONTENT_Y + (CONTENT_HEIGHT >> 1),
            9,
        ),
        ConfirmationQuestion::Message(message) => {
            let font = pack.font(1);
            let lines =
                wrap_help_description(pack, message, CONTENT_WIDTH - 24, CONTENT_WIDTH - 24);
            let block_height = lines.len() as i32 * font.height();
            let first_y = CONTENT_Y + (CONTENT_HEIGHT - block_height) / 2;
            for (line, glyphs) in lines.iter().enumerate() {
                draw_glyph_run(
                    surface,
                    font,
                    glyphs,
                    CONTENT_X + CONTENT_WIDTH / 2,
                    first_y + line as i32 * font.height(),
                    1,
                );
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmationAction {
    MainMenu,
    LoadGame,
    OverwriteSave,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfirmationChrome {
    pub action: ConfirmationAction,
}

/// The host-agnostic play flow: which chrome screen is up and how raw input
/// maps onto it. Hosts feed [`ChromeInput`]s and apply [`ChromeAction`]s;
/// gameplay input that chrome does not capture keeps flowing through the
/// host's existing `InputCommand` mapping.
#[derive(Debug, Clone)]
pub enum ChromeScreen {
    MainMenu(MainMenuChrome),
    Narrative(OpeningNarrative),
    Playing,
    List(ListChrome),
    /// The first-boot ENABLE_SOUND confirmation, shown whenever the stored
    /// sound setting is 1 — every boot, exactly as the original asks.
    SoundConfirm,
    /// Confirmation shown before abandoning an unsaved pause-menu visit.
    Confirmation(ConfirmationChrome),
    /// The recovered settings screen.
    Settings(SettingsChrome),
    /// The recovered InformationScreen (Help / About).
    Information(InformationChrome),
    /// The recovered equipment screen (pause-menu Inventory row).
    Inventory(EquipmentChrome),
    /// The recovered character screen (pause-menu Character row). Its
    /// cursor persists on [`PlayChrome`], exactly as Java keeps the screen
    /// instance alive across activations.
    Character,
    /// **Accepted port addition.** The PDA map, opened by using the PDA in the
    /// equipment screen. It draws the rooms of this level the player has stood
    /// in and where they are standing now; see [`crate::pda`].
    PdaMap(PdaMapChrome),
    /// The recovered item-transfer / trade screens. Unlike every other
    /// chrome screen these are not entered by a key: the world opens them
    /// from `dispatchWorldEntityInteraction`, so the flow follows the
    /// engine's `ShopState` in and out.
    Exchange(ExchangeChrome),
}

impl ChromeScreen {
    /// The active screen as the shared audio director names it.
    ///
    /// The menu-music edge is a screen-flow decision, so the mapping from
    /// chrome screen to [`ScreenKind`] belongs beside the flow rather than
    /// in each host: both the desktop host and the browser host used to
    /// carry their own copy of this match, and a screen added to one and
    /// not the other would have silently changed only one host's music.
    pub fn audio_kind(&self) -> ScreenKind {
        match self {
            ChromeScreen::MainMenu(_) => ScreenKind::MainMenu,
            ChromeScreen::Narrative(_) => ScreenKind::Narrative,
            ChromeScreen::Playing => ScreenKind::Playing,
            ChromeScreen::List(_) => ScreenKind::List,
            ChromeScreen::SoundConfirm => ScreenKind::SoundConfirm,
            ChromeScreen::Confirmation(_) => ScreenKind::List,
            ChromeScreen::Settings(_) => ScreenKind::Settings,
            // Help/About sit over the menu and keep its music playing.
            ChromeScreen::Information(_) => ScreenKind::Information,
            // The inventory and character screens are pause-family: silent,
            // like the list menu they open from. The exchange screens are
            // opened from the world and are silent too; the director only
            // acts on main-menu edges, so they share the kind.
            ChromeScreen::Inventory(_)
            | ChromeScreen::Character
            | ChromeScreen::PdaMap(_)
            | ChromeScreen::Exchange(_) => ScreenKind::List,
        }
    }

    /// One stable name per chrome screen, shared by both hosts (window
    /// titles, state reporting) and the coverage gate. The names are a
    /// host-visible contract: the browser tests select on them.
    pub fn name(&self) -> &'static str {
        match self {
            ChromeScreen::MainMenu(_) => "main_menu",
            ChromeScreen::Narrative(_) => "narrative",
            ChromeScreen::Playing => "playing",
            ChromeScreen::List(_) => "list",
            ChromeScreen::SoundConfirm => "sound_confirm",
            ChromeScreen::Confirmation(_) => "confirmation",
            ChromeScreen::Settings(_) => "settings",
            ChromeScreen::Information(_) => "information",
            ChromeScreen::Inventory(_) => "inventory",
            ChromeScreen::Character => "character",
            ChromeScreen::PdaMap(_) => "pda_map",
            ChromeScreen::Exchange(_) => "exchange",
        }
    }
}

/// Where the PDA map's own screen starts: immediately under the title band,
/// so the frame's inner top rail — the line the list menu hangs its rows
/// from — is behind the device's screen rather than crossing above it.
const PDA_MAP_TOP: i32 = 19;

/// The window the map is read through, inside the content frame's opening,
/// ending on the frame's own bottom rail.
const PDA_MAP_WINDOW_WIDTH: u32 = 156;
const PDA_MAP_WINDOW_HEIGHT: u32 = 161;

/// How far one key press walks the window across the map, in map pixels.
const PDA_PAN_STEP: i32 = 24;

/// The PDA screen's own state: where the window sits relative to the player.
///
/// Zero is centred on the player, which is where the device opens and where
/// `q` puts it back. Everything else about the screen is read from the
/// campaign, so this is all it has to remember.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PdaMapChrome {
    offset: (i32, i32),
}

impl PdaMapChrome {
    /// Pans by a step, clamped to what the map can actually show.
    ///
    /// The clamp belongs here rather than in the draw: an offset the picture
    /// cannot honour would otherwise keep accumulating while the screen stood
    /// still, and the player would have to pan all the way back before
    /// anything moved again.
    fn pan(
        &mut self,
        x: i32,
        y: i32,
        pack: Option<&ChromePack>,
        snapshot: Option<&stalker_engine::GameSnapshot>,
    ) {
        let wanted = (self.offset.0 + x, self.offset.1 + y);
        self.offset = match pda_map_view(pack, snapshot) {
            Some((map, centred, window)) => {
                let origin = map.clamp_origin((centred.0 + wanted.0, centred.1 + wanted.1), window);
                (origin.0 - centred.0, origin.1 - centred.1)
            }
            // Nothing to pan over: keeping the step is harmless and keeps the
            // screen's state honest about what was pressed.
            None => wanted,
        };
    }

    fn recenter(&mut self) {
        self.offset = (0, 0);
    }
}

/// The PDA window before any pan: the running level's map, the origin that
/// centres it on the player, and the window size in pixels.
type PdaMapView<'a> = (&'a crate::pda::PdaMap, (i32, i32), (u32, u32));

/// The PDA window before any pan: the running level's map, the origin that
/// centres it on the player, and the window size.
///
/// One owner for the framing, so the pan clamp and the draw cannot disagree
/// about where the map is.
fn pda_map_view<'a>(
    pack: Option<&'a ChromePack>,
    snapshot: Option<&stalker_engine::GameSnapshot>,
) -> Option<PdaMapView<'a>> {
    let (pack, snapshot) = (pack?, snapshot?);
    let level = snapshot.level.as_ref()?;
    let gameplay = snapshot.gameplay.as_ref()?;
    let map = pack.pda_maps.level(level)?;
    let window = (PDA_MAP_WINDOW_WIDTH, PDA_MAP_WINDOW_HEIGHT);
    let centre = map.locate(gameplay.camera_position).unwrap_or((
        map.picture.width as f32 / 2.0,
        map.picture.height as f32 / 2.0,
    ));
    let centred = (
        centre.0 as i32 - window.0 as i32 / 2,
        centre.1 as i32 - window.1 as i32 / 2,
    );
    Some((map, centred, window))
}

/// Draws the PDA map screen: this level's picture with the rooms the player
/// has stood in, and the mark where they stand.
///
/// A level the export does not cover — every open-air location — draws the
/// empty field, which is also what a player who has walked nowhere sees. The
/// equipment screen refuses to open this for an unmapped level, so in play the
/// blank is only ever the second case.
fn render_pda_map(
    surface: &mut Surface,
    pack: Option<&ChromePack>,
    snapshot: Option<&stalker_engine::GameSnapshot>,
    chrome: PdaMapChrome,
) {
    surface.reset_clip();
    surface.set_color(0);
    surface.fill_rect(0, 0, WIDTH, HEIGHT);
    let (Some(pack), Some(snapshot)) = (pack, snapshot) else {
        return;
    };
    // The recovered content frame every other full screen wears, and its
    // title band — but no soft-key prompts: the device has nothing to confirm
    // and nothing to choose, so the only key is the one that closes it.
    draw_composite(surface, pack, composite_id::CONTENT_FRAME, 0, 0);
    let title_band = composite_part_bounds(pack, composite_id::DIALOG_FRAME, 2, 9);
    let right_prompt = composite_part_bounds(pack, composite_id::DIALOG_FRAME, 3, 0);
    if let Some(title) = pack
        .language()
        .and_then(|language| pack.encode(&language.hud.pda).ok())
    {
        draw_glyph_run(
            surface,
            pack.font(0),
            &title,
            title_band[0] + title_band[2] / 2,
            title_band[1] + title_band[3] / 2,
            9,
        );
    }
    // The right soft key, the only one this screen answers: the recovered
    // BACK_6 slot, the same word the journal puts there.
    draw_text(
        surface,
        &pack.data.text,
        pack.font(0),
        6,
        right_prompt[0] + right_prompt[2] / 2,
        right_prompt[1] + right_prompt[3] / 2,
        5,
    );
    let Some(gameplay) = snapshot.gameplay.as_ref() else {
        return;
    };
    let Some((map, centred, window)) = pda_map_view(Some(pack), Some(snapshot)) else {
        return;
    };
    let location = gameplay.current_location.max(0) as usize;
    let empty: Vec<bool> = Vec::new();
    let visited = gameplay.visited_by_location.get(location).unwrap_or(&empty);
    let sensed = gameplay.sensed_by_location.get(location).unwrap_or(&empty);
    let rooms: Vec<crate::pda::RoomKnowledge> = (0..visited.len().max(sensed.len()))
        .map(|room| {
            if visited.get(room).copied().unwrap_or(false) {
                crate::pda::RoomKnowledge::Walked
            } else if sensed.get(room).copied().unwrap_or(false) {
                crate::pda::RoomKnowledge::Sensed
            } else {
                crate::pda::RoomKnowledge::Unknown
            }
        })
        .collect();
    // The window opens centred on the player and pans from there.
    let origin = (centred.0 + chrome.offset.0, centred.1 + chrome.offset.1);
    // Inside the frame's opening, which the map is rendered to fit: the frame
    // itself stays visible on every side, and the map reads as the device's
    // own screen rather than as a picture pasted over the chrome.
    let x = (WIDTH - window.0 as i32) / 2;
    crate::pda::draw_map(
        surface,
        map,
        x,
        PDA_MAP_TOP,
        crate::pda::PdaFrame {
            rooms: &rooms,
            camera: gameplay.camera_position,
            origin,
            window,
        },
    );
}

/// A raw chrome input, host-mapped from keys (arrows/WASD, Enter/5, soft
/// keys, digits) and the mouse wheel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChromeInput {
    Left,
    Right,
    Up,
    Down,
    ScrollPrevious,
    ScrollNext,
    /// Physical S on the equipment screen; normalized to Down everywhere
    /// else so existing keypad/menu navigation remains unchanged.
    Sort,
    /// Physical Z: open the carried PDA directly from live play.
    OpenPda,
    Fire,
    SoftLeft,
    SoftRight,
}

/// What the host must do in response to one chrome input.
#[derive(Debug, Clone, PartialEq)]
pub enum ChromeAction {
    /// Queue an engine command.
    Engine(InputCommand),
    /// Start a fresh campaign session (the narrative follows internally).
    StartNewGame,
    /// Restore the host-persisted save and enter play.
    RestoreSave,
    /// Persist the live session into the host's single save slot.
    PersistSave,
    /// Apply the host's fullscreen presentation mode. The shared widget owns
    /// the row and displayed state; the browser/window host owns the API.
    SetFullscreen { fullscreen: bool },
    /// Ask a capable host to open its save-file picker.
    UploadSave,
    /// Ask a capable host to download the current save slot.
    DownloadSave,
    /// Apply the recovered settings live: the audio director's
    /// sound/vibration gates, with the channel stopped when sound turns off.
    ApplySettings {
        sound: bool,
        vibration: bool,
        aim_assist: bool,
        auto_reload: bool,
        recoil: bool,
        auto_pickup: bool,
    },
    /// Persist the recovered settings record (the settings screen's Back
    /// key and the boot confirm's DISABLE_SOUND arm both save), applying
    /// them too. The language rides along: it is a modern setting, but it
    /// belongs to the same profile record a player expects to survive a
    /// reload.
    PersistSettings {
        sound: bool,
        vibration: bool,
        aim_assist: bool,
        auto_reload: bool,
        recoil: bool,
        auto_pickup: bool,
        locale: String,
    },
    /// Erase the host's stored save.
    ///
    /// The recovered ending clears the player profile, and the profile is
    /// what puts the Continue row on the main menu. Only the host knows where
    /// the save lives (IndexedDB in the browser, a file natively), so the
    /// flow asks rather than deletes.
    DiscardSave,
    /// Load another language into the running `ChromePack`
    /// (`ChromePack::set_locale`). The host owns the archive, so it performs
    /// the swap; the flow only decides which language is next.
    SelectLocale { tag: String },
    /// The equipment toggle's equip half: apply the recovered
    /// `activateInventoryItem` to the engine session, for the **carried slot**
    /// the carousel cursor is on.
    ///
    /// The recovered screen hands over `inventoryItemIds[selected]` — an item
    /// ID — which cannot say which of two identical copies the player meant.
    /// The slot can. See `GameplayState::slot_accurate_item_selection`.
    ActivateItem { slot: usize },
    /// The equipment toggle's take-off half (`deactivateInventoryItem`), for
    /// the same carried slot.
    DeactivateItem { slot: usize },
    /// Stable-sort the campaign's carried inventory.
    SortInventory,
    /// The character screen's left soft key (`upgradeAttribute`).
    UpgradeAttribute { attribute_index: usize },
}

/// Turns the dialogue screen's right-soft/FIRE confirmation into the one
/// engine command that advances its current state. A terminal line has no
/// choice rows by design, but it still needs the recovered extra dismissal
/// press; `DialogueChoice` reaches the session's finished-machine arm before
/// it ever interprets the otherwise irrelevant index.
fn dialogue_advance_action(
    dialogue: &mut crate::hud::DialogueChromeState,
    view: Option<&stalker_engine::DialogueView>,
) -> Vec<ChromeAction> {
    let Some(view) = view else {
        return Vec::new();
    };
    if view.finished {
        return vec![ChromeAction::Engine(InputCommand::DialogueChoice {
            index: 0,
        })];
    }
    dialogue
        .selected_choice(&view.choices)
        .map(|index| vec![ChromeAction::Engine(InputCommand::DialogueChoice { index })])
        .unwrap_or_default()
}

/// Generic parent-window ownership for chrome with child windows.
///
/// The active window lives outside the stack; opening moves that exact value
/// into `parents`, and closing moves it back. No child has to know the type or
/// cursor model of the window it returns to.
#[derive(Debug, Clone)]
struct WindowStack<T> {
    parents: Vec<T>,
}

impl<T> Default for WindowStack<T> {
    fn default() -> Self {
        Self {
            parents: Vec::new(),
        }
    }
}

impl<T> WindowStack<T> {
    fn open(&mut self, active: &mut T, child: T) {
        self.parents.push(std::mem::replace(active, child));
    }

    fn close(&mut self, active: &mut T, fallback: T) {
        *active = self.parents.pop().unwrap_or(fallback);
    }

    fn clear(&mut self) {
        self.parents.clear();
    }
}

/// The shared play flow (`PlayChrome`).
pub struct PlayChrome {
    pub screen: ChromeScreen,
    /// Inactive parent windows retained while a child window is open.
    ///
    /// This is the single owner of return state for every chrome window:
    /// children carry no copied cursor, and closing one restores the exact
    /// screen instance that opened it.
    window_stack: WindowStack<ChromeScreen>,
    /// The flow-owned settings: `[sound, vibration, aim assist, auto
    /// reload, recoil, auto pickup]`, 0/1, seeded from the host's persisted
    /// record via [`Self::set_settings`]. Recoil is the recovered
    /// behaviour, so it is the one gameplay row that defaults on.
    pub settings: [i8; 6],
    /// Host presentation state displayed by the shared settings widget.
    fullscreen: bool,
    /// Whether this host can import/export save files. Browser play enables
    /// the two action rows; native play leaves them hidden until it has an
    /// equivalent file-picker contract.
    save_transfer: bool,
    /// The chosen language. The flow owns the choice; the host owns the
    /// content it is loaded from, seeds this from the tree's own default and
    /// resyncs it to whatever its pack actually holds when a load fails.
    locale: String,
    /// The tags the language row cycles, in the order the content tree
    /// declares. Seeded by the host from the pack, which is the one owner:
    /// this is a derived view of it, never a second list.
    languages: Vec<String>,
    /// The character screen's cursor: Java constructs the screen once and
    /// `activate` is `return true;`, so the cursor survives across opens
    /// (and across new games) for the whole application run.
    pub character: CharacterChrome,
    /// `ItemCarousel.context` — the class static, 0 until the first
    /// equipment paint assigns EQUIPMENT. A carousel key arriving before
    /// that paint finds the no-context default arm and stores nothing.
    carousel_context: i32,
    /// Engine commands the paint side produced (the narrative scroll running
    /// out); hosts drain them into the next frame's command queue, exactly
    /// as the original's paint sets `openingNarrativeFinished` for the next
    /// update to consume.
    pending_engine: Vec<InputCommand>,
    /// The repaint `Application.showScreen` posts at every activation
    /// (`canvas.repaint()`), still owed.
    ///
    /// MIDP delivers `Canvas.paint` and `Canvas.keyPressed` through one
    /// serialized event queue, so the repaint an activation enqueues is
    /// always serviced before the key the player presses next. Both of our
    /// hosts instead run a free frame loop and route input straight from the
    /// OS/DOM event, which lets a key overtake the activation's paint. The
    /// screens rely on that ordering: `EquipmentScreen.render` is what
    /// assigns `ItemCarousel.context`, and `EquipmentScreen.keyPressed` —
    /// unlike the transfer and trade screens, which re-establish the static
    /// themselves — never sets it, so an arrow that overtakes the first
    /// equipment paint finds the boot value and is silently dropped.
    ///
    /// Hosts therefore service this latch (`Canvas.serviceRepaints()`)
    /// before they route input; see [`Self::repaint_pending`].
    repaint_pending: bool,
}

impl PlayChrome {
    /// Opens on the recovered boot flow: the ENABLE_SOUND confirmation when
    /// the stored sound setting is 1 (the original asks on every such boot),
    /// the silent main menu otherwise. Save-dependent rows are derived from
    /// the host's actual slot at input and paint time.
    pub fn new() -> Self {
        let mut flow = Self {
            screen: ChromeScreen::SoundConfirm,
            window_stack: WindowStack::default(),
            settings: [1, 1, 0, 0, 1, 0],
            fullscreen: false,
            save_transfer: false,
            locale: String::new(),
            languages: Vec::new(),
            character: CharacterChrome::default(),
            carousel_context: 0,
            pending_engine: Vec::new(),
            // `Application`'s constructor ends in `requestRepaint()`.
            repaint_pending: true,
        };
        flow.decide_boot_screen();
        flow
    }

    /// `Application.showScreen`: install the activated screen and post the
    /// repaint that call makes (`this.canvas.repaint()`). Every screen
    /// change goes through here so no activation can lose its paint.
    fn show_screen(&mut self, screen: ChromeScreen) {
        self.screen = screen;
        self.window_stack.clear();
        self.repaint_pending = true;
    }

    /// Open a child window while retaining its exact parent. Child windows
    /// use this common path regardless of whether the parent is the main menu
    /// or the pause menu.
    fn open_window(&mut self, screen: ChromeScreen) {
        self.window_stack.open(&mut self.screen, screen);
        self.repaint_pending = true;
    }

    /// Close a child window and restore its exact parent. `fallback` serves
    /// direct test/debug activations which did not enter through a parent.
    fn close_window(&mut self, fallback: ChromeScreen) {
        self.window_stack.close(&mut self.screen, fallback);
        self.repaint_pending = true;
    }

    /// Whether an activation's repaint is still owed. Hosts must service it
    /// (paint the chrome) before routing the next input, which is the
    /// ordering MIDP's single serialized event queue gives the original.
    pub fn repaint_pending(&self) -> bool {
        self.repaint_pending
    }

    /// Enables the separated, valueless save-transfer rows in Settings.
    pub fn set_save_transfer(&mut self, available: bool) {
        self.save_transfer = available;
    }

    /// The archival page's direct-start affordance: jump the flow straight
    /// into gameplay. An activation like any other, so it posts its repaint.
    pub fn skip_to_play(&mut self) {
        self.show_screen(ChromeScreen::Playing);
    }

    /// Reveals the recovered death screen when the optional `death_music`
    /// sequence expires, closing any pause-family child window first.
    pub fn show_death_music_game_over(&mut self) {
        self.show_screen(ChromeScreen::Playing);
    }

    /// Open the recovered main menu, in whichever variant the current player
    /// profile calls for (`MainMenuScreen.selectMenuVariant`).
    pub fn show_main_menu(&mut self) {
        self.show_screen(ChromeScreen::MainMenu(MainMenuChrome::new()));
    }

    /// The recovered `FinishStartupTransition` split: `sound_setting != 1`
    /// goes straight to the menu (nominally WITH_MUSIC; the disabled gate
    /// keeps it silent), 1 asks the ENABLE_SOUND confirmation.
    fn decide_boot_screen(&mut self) {
        self.show_screen(if self.settings[0] == 1 {
            ChromeScreen::SoundConfirm
        } else {
            ChromeScreen::MainMenu(MainMenuChrome::new())
        });
    }

    /// The chosen language, empty until the host has seeded one.
    pub fn locale(&self) -> &str {
        &self.locale
    }

    /// The languages the row cycles, in tree order.
    pub fn languages(&self) -> &[String] {
        &self.languages
    }

    /// Seeds the languages the row offers. Call right after construction,
    /// from the pack: the content tree is the one owner of which languages
    /// exist, and this is the flow's derived view of it.
    pub fn set_languages(&mut self, tags: Vec<String>) {
        self.languages = tags;
        let last = visible_settings_rows(self.languages.len() > 1, self.save_transfer).count() - 1;
        if let ChromeScreen::Settings(settings) = &mut self.screen {
            settings.selected = settings.selected.min(last);
        }
    }

    /// Where the language row sits, when the content gives it anything to do.
    ///
    /// One language is not a choice, and no language is a raw research
    /// archive; in either case the row is absent.
    pub fn language_row(&self) -> Option<usize> {
        (self.languages.len() > 1).then_some(LANGUAGE_ROW_INDEX)
    }

    /// How many rows the settings cursor walks.
    pub fn settings_row_count(&self) -> usize {
        visible_settings_rows(self.language_row().is_some(), self.save_transfer).count()
    }

    /// Synchronizes a host-initiated fullscreen change (for example Escape
    /// leaving browser fullscreen) back into the one shared settings row.
    pub fn set_fullscreen(&mut self, fullscreen: bool) {
        self.fullscreen = fullscreen;
        self.repaint_pending = true;
    }

    /// Relatches an index-based pause cursor when the host's real save slot
    /// inserts or removes Load Game. No save state is retained here: this is
    /// only the same semantic-cursor repair used by other dynamic lists.
    pub fn save_slot_changed(&mut self, was_available: bool, is_available: bool) {
        if was_available == is_available {
            return;
        }
        if let ChromeScreen::List(list) = &mut self.screen {
            if list.context == ListContext::PauseMenu {
                let selected_row = visible_pause_menu_rows(was_available).nth(list.selected);
                list.selected = selected_row
                    .and_then(|selected| {
                        visible_pause_menu_rows(is_available).position(|row| row == selected)
                    })
                    .unwrap_or_else(|| {
                        visible_pause_menu_rows(is_available)
                            .position(|row| row == PauseMenuRow::SaveGame)
                            .unwrap_or(0)
                    });
            }
        }
        self.repaint_pending = true;
    }

    /// The language the row moves to after the current one, wrapping round.
    fn next_locale(&self) -> Option<&str> {
        if self.languages.is_empty() {
            return None;
        }
        let index = self
            .languages
            .iter()
            .position(|tag| tag == &self.locale)
            .map_or(0, |index| (index + 1) % self.languages.len());
        self.languages.get(index).map(String::as_str)
    }

    /// Seeds the persisted language. Call right after construction, beside
    /// [`Self::set_settings`]; the host must load the same language into its
    /// `ChromePack`, which is what actually changes the pixels.
    ///
    /// Whatever the host says is accepted verbatim: the host loaded the pack
    /// and is the only one who knows which language actually reached the
    /// screen, and a row that disagreed with the pixels would be worse than
    /// no row at all.
    pub fn set_locale(&mut self, tag: &str) {
        self.locale = tag.to_owned();
    }

    /// Seeds the persisted settings record. Call right after construction,
    /// before the first input or paint: it re-decides the boot screen.
    pub fn set_settings(
        &mut self,
        sound: bool,
        vibration: bool,
        aim_assist: bool,
        auto_reload: bool,
        recoil: bool,
        auto_pickup: bool,
    ) {
        self.settings = [
            i8::from(sound),
            i8::from(vibration),
            i8::from(aim_assist),
            i8::from(auto_reload),
            i8::from(recoil),
            i8::from(auto_pickup),
        ];
        if matches!(
            self.screen,
            ChromeScreen::SoundConfirm | ChromeScreen::MainMenu(_)
        ) {
            self.decide_boot_screen();
        }
    }

    /// The player's auto-reload setting.
    pub fn auto_reload_enabled(&self) -> bool {
        self.settings[3] == 1
    }

    /// The player's auto-pickup setting.
    pub fn auto_pickup_enabled(&self) -> bool {
        self.settings[5] == 1
    }

    /// The player's recoil setting. Recovered behaviour, so it starts on.
    pub fn recoil_enabled(&self) -> bool {
        self.settings[4] == 1
    }

    pub fn aim_assist_enabled(&self) -> bool {
        self.settings[2] == 1
    }

    /// Consumes one frame's engine events: the terminal expiries the world
    /// reports instead of performing.
    ///
    /// `World.expireTimedWorldMode` has exactly two arms, DEATH and ENDING,
    /// and both run `GameplayScreen.unloadGameplayAndReturnToMenu()` —
    /// `World.unloadWorld()`, `ResourceManager.loadInitialUiImages()`, then
    /// `showScreen(mainMenuScreen, MainMenuContext.SHOW_WITH_MUSIC)`.
    /// Unloading and screen ownership are host concerns, so the engine
    /// reports the expiry as [`GameEvent::GameOver`] /
    /// [`GameEvent::CampaignCompleted`] and leaves the mode where it is.
    /// This is that report's consumer, and the reason it must exist is that
    /// both modes are inert on the engine side: `handleGameplayInput`
    /// returns immediately for DEATH and ENDING and `advanceWorldMode` has
    /// no arm for either, so a world that reaches one and is never taken off
    /// the play screen paints the same frame and refuses every gameplay key
    /// for the rest of the run.
    ///
    /// The menu comes back with the recovered "Loading" row gate unchanged:
    /// the DEATH route never touches the player profile — only the ending's
    /// `trigger_ending` does, which the host's save store owns.
    ///
    /// [`GameEvent::EndingTriggered`] is the third arm, and the one the DEATH
    /// route deliberately does not share. Ghost's final node runs
    /// `Application.instance.playerCount = 0` before it arms the timed ENDING
    /// mode (`GameState.java:2638`), and `playerCount` is what
    /// `MainMenuScreen.selectMenuVariant` reads to decide whether the menu
    /// offers Continue at all. So finishing the campaign erases the profile:
    /// the flow drops its "Loading" row here, and the returned
    /// [`ChromeAction::DiscardSave`] tells the host to drop the stored save
    /// with it. Without the second half the row simply comes back on reload,
    /// because the store still has the entry.
    ///
    /// Hosts call this once per advanced frame, beside
    /// [`hud::HudState::observe`], and act on what comes back. Landing on the
    /// main menu makes [`Self::gameplay_active`] false, so the session stops
    /// advancing and the repeated expiry report stops with it.
    pub fn observe_events(&mut self, events: &[GameEvent]) -> Vec<ChromeAction> {
        let mut actions = Vec::new();
        if events
            .iter()
            .any(|event| matches!(event, GameEvent::EndingTriggered))
        {
            actions.push(ChromeAction::DiscardSave);
        }
        let terminal = events
            .iter()
            .any(|event| matches!(event, GameEvent::GameOver | GameEvent::CampaignCompleted));
        if terminal && !matches!(self.screen, ChromeScreen::MainMenu(_)) {
            self.show_screen(ChromeScreen::MainMenu(MainMenuChrome::new()));
        }
        actions
    }

    /// Whether the host should advance the engine session this frame. The
    /// menu freezes the world exactly as the original screen does; the
    /// narrative is a live engine mode whose clocks run. The pause-family
    /// screens (list, inventory, character) keep advancing the paused
    /// session so queued engine commands flow, exactly like the list menu;
    /// the Information screen belongs to the main menu and never advances.
    pub fn gameplay_active(&self) -> bool {
        matches!(
            self.screen,
            ChromeScreen::Playing
                | ChromeScreen::List(_)
                | ChromeScreen::Narrative(_)
                | ChromeScreen::Inventory(_)
                | ChromeScreen::Character
                | ChromeScreen::Exchange(_)
                | ChromeScreen::Confirmation(_)
        )
    }

    /// Follows the engine's `ShopState` on and off screen.
    ///
    /// The exchange screens are the one pair the world opens by itself:
    /// `dispatchWorldEntityInteraction` installs them from inside the
    /// gameplay update, and the engine's own update then stops simulating
    /// until they close. The flow therefore has to watch the state rather
    /// than wait for a key — without this the screen is up in the engine,
    /// invisible on screen, and unreachable by input, which is exactly the
    /// freeze the playtest hit when a corpse pickup opened one.
    ///
    /// Call at the top of both input routing and painting, so a screen the
    /// engine opened mid-frame is live for the very next of either.
    fn sync_exchange_screen(
        &mut self,
        snapshot: Option<&stalker_engine::GameSnapshot>,
        pack: Option<&ChromePack>,
        wall_now: i64,
    ) {
        let shop = snapshot
            .and_then(|snapshot| snapshot.gameplay.as_ref())
            .and_then(|gameplay| gameplay.shop.as_ref());
        match (&self.screen, shop) {
            // The world opened one: enter it. Only `Playing` can be
            // interrupted this way — the pause family cannot reach an
            // interaction.
            (ChromeScreen::Playing, Some(shop)) => {
                let (Some(snapshot), Some(pack)) = (snapshot, pack) else {
                    return;
                };
                if snapshot.gameplay.is_none() {
                    return;
                }
                let gameplay = snapshot.gameplay.as_ref().expect("checked above");
                self.show_screen(ChromeScreen::Exchange(ExchangeChrome::open(
                    pack,
                    shop.screen,
                    shop,
                    gameplay,
                    &snapshot.inventory,
                    wall_now,
                )));
            }
            // The engine closed it (the right soft key, or the transfer
            // list running out): hand the frame back to the HUD.
            (ChromeScreen::Exchange(_), None) => self.show_screen(ChromeScreen::Playing),
            _ => {}
        }
    }

    /// Drains the engine commands the paint side produced this frame.
    pub fn take_engine_commands(&mut self) -> Vec<InputCommand> {
        std::mem::take(&mut self.pending_engine)
    }

    /// Whether chrome consumes directional/fire input this frame (menus and
    /// dialogue selection) instead of the host's aim mapping.
    pub fn captures_input(&self, mode: Option<PlayMode>) -> bool {
        !matches!(self.screen, ChromeScreen::Playing)
            || matches!(mode, Some(PlayMode::Dialogue) | Some(PlayMode::WorldMap))
    }

    /// Routes one chrome input. `mode` is the engine's current play mode;
    /// `snapshot` feeds list rows and dialogue selection bounds; `pack`
    /// feeds the pack-derived geometry of the inventory carousel and the
    /// information scroll (hosts always supply it — a `None` leaves those
    /// two screens' geometry-dependent keys inert).
    pub fn handle_input(
        &mut self,
        input: ChromeInput,
        snapshot: Option<&stalker_engine::GameSnapshot>,
        pack: Option<&ChromePack>,
        dialogue: &mut crate::hud::DialogueChromeState,
        wall_now: i64,
    ) -> Vec<ChromeAction> {
        self.handle_input_with_save(input, false, snapshot, pack, dialogue, wall_now)
    }

    pub fn handle_input_with_save(
        &mut self,
        input: ChromeInput,
        save_available: bool,
        snapshot: Option<&stalker_engine::GameSnapshot>,
        pack: Option<&ChromePack>,
        dialogue: &mut crate::hud::DialogueChromeState,
        wall_now: i64,
    ) -> Vec<ChromeAction> {
        self.handle_input_with_easter(
            input,
            save_available,
            false,
            snapshot,
            pack,
            dialogue,
            wall_now,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn handle_input_with_easter(
        &mut self,
        input: ChromeInput,
        save_available: bool,
        letov_easter_egg: bool,
        snapshot: Option<&stalker_engine::GameSnapshot>,
        pack: Option<&ChromePack>,
        dialogue: &mut crate::hud::DialogueChromeState,
        wall_now: i64,
    ) -> Vec<ChromeAction> {
        let mode = snapshot
            .and_then(|snapshot| snapshot.gameplay.as_ref())
            .map(|gameplay| gameplay.mode);
        // A screen the world opened since the last paint takes this key.
        self.sync_exchange_screen(snapshot, pack, wall_now);
        let input = if matches!(input, ChromeInput::Sort)
            && !matches!(self.screen, ChromeScreen::Inventory(_))
        {
            ChromeInput::Down
        } else if matches!(self.screen, ChromeScreen::Exchange(_)) {
            input
        } else {
            match input {
                ChromeInput::ScrollPrevious => ChromeInput::Up,
                ChromeInput::ScrollNext => ChromeInput::Down,
                input => input,
            }
        };
        match &mut self.screen {
            ChromeScreen::MainMenu(menu) => match input {
                ChromeInput::Left => {
                    menu.move_previous(save_available);
                    Vec::new()
                }
                ChromeInput::Right => {
                    menu.move_next(save_available);
                    Vec::new()
                }
                ChromeInput::Fire => match menu.selected_action(save_available) {
                    MenuEntryAction::NewGame => {
                        self.show_screen(ChromeScreen::Narrative(OpeningNarrative::begin(
                            wall_now,
                        )));
                        vec![ChromeAction::StartNewGame]
                    }
                    MenuEntryAction::LoadSave => {
                        self.show_screen(ChromeScreen::Playing);
                        // Saves are commonly created from the pause menu and
                        // therefore persist a paused session. Loading one from
                        // the main menu must enter live play, just like the
                        // pause-menu Load Game path below.
                        vec![
                            ChromeAction::Engine(InputCommand::Pause { paused: false }),
                            ChromeAction::RestoreSave,
                        ]
                    }
                    MenuEntryAction::Settings => {
                        self.open_window(ChromeScreen::Settings(SettingsChrome::open(wall_now)));
                        Vec::new()
                    }
                    MenuEntryAction::Help => {
                        self.open_window(ChromeScreen::Information(InformationChrome::open(
                            information_context::HELP,
                        )));
                        Vec::new()
                    }
                    MenuEntryAction::About => {
                        self.open_window(ChromeScreen::Information(InformationChrome::open(
                            information_context::ABOUT,
                        )));
                        Vec::new()
                    }
                    MenuEntryAction::Unsupported => Vec::new(),
                },
                _ => Vec::new(),
            },
            ChromeScreen::Information(information) => {
                let back = match pack {
                    Some(pack) => information.key_pressed(input, pack),
                    // Scrolling needs the recovered font metrics; the back
                    // key does not.
                    None => matches!(input, ChromeInput::SoftRight),
                };
                if back {
                    // The recovered MENU_1 route: back to the menu with
                    // music (the host's menu edge replays the track).
                    self.close_window(ChromeScreen::MainMenu(MainMenuChrome::new()));
                }
                Vec::new()
            }
            ChromeScreen::Inventory(equipment) => {
                let (Some(snapshot), Some(pack)) = (snapshot, pack) else {
                    return Vec::new();
                };
                let Some(gameplay) = snapshot.gameplay.as_ref() else {
                    return Vec::new();
                };
                match equipment.key_pressed(
                    input,
                    gameplay,
                    &snapshot.inventory,
                    pack,
                    wall_now,
                    self.carousel_context,
                ) {
                    EquipmentOutcome::None => Vec::new(),
                    EquipmentOutcome::BackToPauseMenu => {
                        self.close_window(ChromeScreen::List(ListChrome::pause_menu(wall_now)));
                        Vec::new()
                    }
                    EquipmentOutcome::ActivateItem { slot } => {
                        vec![ChromeAction::ActivateItem { slot }]
                    }
                    EquipmentOutcome::DeactivateItem { slot } => {
                        vec![ChromeAction::DeactivateItem { slot }]
                    }
                    EquipmentOutcome::OpenPdaMap => {
                        self.open_window(ChromeScreen::PdaMap(PdaMapChrome::default()));
                        Vec::new()
                    }
                    EquipmentOutcome::SortItems => vec![ChromeAction::SortInventory],
                }
            }
            ChromeScreen::Exchange(exchange) => {
                let (Some(snapshot), Some(pack)) = (snapshot, pack) else {
                    return Vec::new();
                };
                let Some(gameplay) = snapshot.gameplay.as_ref() else {
                    return Vec::new();
                };
                let Some(shop) = gameplay.shop.as_ref() else {
                    return Vec::new();
                };
                // Every arm is an engine command; the screen leaves when the
                // engine's own close arm drops the shop state.
                let command = match exchange.key_pressed(
                    input,
                    shop,
                    gameplay,
                    &snapshot.inventory,
                    pack,
                    wall_now,
                ) {
                    ExchangeOutcome::None => return Vec::new(),
                    ExchangeOutcome::SwitchPanel => InputCommand::ShopSwitchPanel,
                    ExchangeOutcome::Previous => InputCommand::ShopPrevious,
                    ExchangeOutcome::Next => InputCommand::ShopNext,
                    ExchangeOutcome::BrowseNext => InputCommand::ShopBrowseNext,
                    ExchangeOutcome::BrowsePrevious => InputCommand::ShopBrowsePrevious,
                    ExchangeOutcome::Confirm => InputCommand::ShopConfirm,
                    ExchangeOutcome::Close => InputCommand::ShopClose,
                };
                vec![ChromeAction::Engine(command)]
            }
            ChromeScreen::PdaMap(map) => {
                // WASD walks the window across the map, `q` puts it back on
                // the player, and the right soft key closes the device. There
                // is nothing to select, so nothing answers Fire.
                match input {
                    ChromeInput::Left => map.pan(-PDA_PAN_STEP, 0, pack, snapshot),
                    ChromeInput::Right => map.pan(PDA_PAN_STEP, 0, pack, snapshot),
                    ChromeInput::Up => map.pan(0, -PDA_PAN_STEP, pack, snapshot),
                    ChromeInput::Down => map.pan(0, PDA_PAN_STEP, pack, snapshot),
                    ChromeInput::SoftLeft => map.recenter(),
                    _ => {}
                }
                if matches!(input, ChromeInput::SoftRight) {
                    match (pack, snapshot) {
                        (Some(pack), Some(snapshot)) => {
                            self.close_window(ChromeScreen::Inventory(EquipmentChrome::open(
                                pack,
                                &snapshot.inventory,
                                wall_now,
                            )));
                        }
                        // Without a pack there is no equipment screen to draw;
                        // the pause menu is the honest place to land.
                        _ => {
                            self.close_window(ChromeScreen::List(ListChrome::pause_menu(wall_now)))
                        }
                    }
                }
                Vec::new()
            }
            ChromeScreen::Character => match self.character.key_pressed(input) {
                CharacterOutcome::None => Vec::new(),
                CharacterOutcome::BackToPauseMenu => {
                    self.close_window(ChromeScreen::List(ListChrome::pause_menu(wall_now)));
                    Vec::new()
                }
                CharacterOutcome::UpgradeAttribute(index) => {
                    vec![ChromeAction::UpgradeAttribute {
                        attribute_index: index.max(0) as usize,
                    }]
                }
            },
            ChromeScreen::SoundConfirm => match input {
                // The right soft key is "Yes": sound stays enabled and the
                // menu opens with music.
                ChromeInput::SoftRight => {
                    self.show_screen(ChromeScreen::MainMenu(MainMenuChrome::new()));
                    Vec::new()
                }
                // The left soft key is "No": the recovered DISABLE_SOUND arm
                // writes setting 0, saves the record, and opens the menu.
                ChromeInput::SoftLeft => {
                    self.settings[0] = 0;
                    self.show_screen(ChromeScreen::MainMenu(MainMenuChrome::new()));
                    vec![ChromeAction::PersistSettings {
                        sound: false,
                        vibration: self.settings[1] == 1,
                        aim_assist: self.settings[2] == 1,
                        auto_reload: self.settings[3] == 1,
                        recoil: self.settings[4] == 1,
                        auto_pickup: self.settings[5] == 1,
                        locale: self.locale.clone(),
                    }]
                }
                _ => Vec::new(),
            },
            ChromeScreen::Confirmation(confirm) => match input {
                ChromeInput::SoftLeft => {
                    self.close_window(ChromeScreen::List(ListChrome::pause_menu(wall_now)));
                    Vec::new()
                }
                // Soft keys only, as the recovered SoundConfirm listens: the
                // menu entry that opened this dialog activates on FIRE, so
                // accepting FIRE here would let one double-tap confirm a
                // destructive action after a single repaint.
                ChromeInput::SoftRight => match confirm.action {
                    ConfirmationAction::MainMenu => {
                        self.show_screen(ChromeScreen::MainMenu(MainMenuChrome::new()));
                        Vec::new()
                    }
                    ConfirmationAction::LoadGame => {
                        self.show_screen(ChromeScreen::Playing);
                        vec![
                            ChromeAction::Engine(InputCommand::Pause { paused: false }),
                            ChromeAction::RestoreSave,
                        ]
                    }
                    ConfirmationAction::OverwriteSave => {
                        self.close_window(ChromeScreen::List(ListChrome::pause_menu(wall_now)));
                        if let ChromeScreen::List(list) = &mut self.screen {
                            list.saved_this_visit = true;
                        }
                        vec![ChromeAction::PersistSave]
                    }
                },
                _ => Vec::new(),
            },
            ChromeScreen::Settings(settings) => match input {
                ChromeInput::Up => {
                    let rows =
                        visible_settings_rows(self.languages.len() > 1, self.save_transfer).count();
                    settings.selected = (settings.selected + rows - 1) % rows;
                    Vec::new()
                }
                ChromeInput::Down => {
                    let rows =
                        visible_settings_rows(self.languages.len() > 1, self.save_transfer).count();
                    settings.selected = (settings.selected + 1) % rows;
                    Vec::new()
                }
                // `SettingsScreen.keyPressed`: FIRE or the right soft key
                // toggles the selected value and applies it live. The added
                // language row cycles instead of toggling, and the host
                // reloads the text table and font faces under it.
                ChromeInput::Fire | ChromeInput::SoftRight => {
                    let context = settings.context();
                    let wall_now_entered = wall_now;
                    let row = visible_settings_rows_in(
                        context,
                        self.languages.len() > 1,
                        self.save_transfer,
                    )
                    .nth(settings.selected);
                    match row {
                        Some(SettingsRowKind::Gameplay) => {
                            self.open_window(ChromeScreen::Settings(
                                SettingsChrome::open_gameplay(wall_now_entered),
                            ));
                            Vec::new()
                        }
                        Some(SettingsRowKind::Language) if self.languages.len() > 1 => {
                            let Some(next) = self.next_locale().map(str::to_owned) else {
                                return Vec::new();
                            };
                            self.locale = next.clone();
                            vec![ChromeAction::SelectLocale { tag: next }]
                        }
                        Some(SettingsRowKind::Toggle { setting, .. }) => {
                            self.settings[setting] =
                                if self.settings[setting] == 0 { 1 } else { 0 };
                            vec![ChromeAction::ApplySettings {
                                sound: self.settings[0] == 1,
                                vibration: self.settings[1] == 1,
                                aim_assist: self.settings[2] == 1,
                                auto_reload: self.settings[3] == 1,
                                recoil: self.settings[4] == 1,
                                auto_pickup: self.settings[5] == 1,
                            }]
                        }
                        Some(SettingsRowKind::Fullscreen) => {
                            self.fullscreen = !self.fullscreen;
                            vec![ChromeAction::SetFullscreen {
                                fullscreen: self.fullscreen,
                            }]
                        }
                        Some(SettingsRowKind::UploadSave) => vec![ChromeAction::UploadSave],
                        Some(SettingsRowKind::DownloadSave) if save_available => {
                            vec![ChromeAction::DownloadSave]
                        }
                        _ => Vec::new(),
                    }
                }
                // The left soft key: the recovered SAVE_SETTINGS route back
                // through the shared child-window stack. Main-menu settings
                // return to the main menu; pause-menu settings return to the
                // exact pause-list cursor that opened them.
                ChromeInput::SoftLeft => {
                    // The gameplay subwindow is a child of the settings
                    // list: its back key returns there through the same
                    // window stack, and only leaving settings itself
                    // persists the record.
                    self.close_window(ChromeScreen::MainMenu(MainMenuChrome::new()));
                    if matches!(
                        self.screen,
                        ChromeScreen::Settings(ref parent)
                            if parent.context() == SettingsContext::Device
                    ) {
                        return Vec::new();
                    }
                    vec![ChromeAction::PersistSettings {
                        sound: self.settings[0] == 1,
                        vibration: self.settings[1] == 1,
                        aim_assist: self.settings[2] == 1,
                        auto_reload: self.settings[3] == 1,
                        recoil: self.settings[4] == 1,
                        auto_pickup: self.settings[5] == 1,
                        locale: self.locale.clone(),
                    }]
                }
                _ => Vec::new(),
            },
            ChromeScreen::Narrative(_) => match input {
                // The recovered skip is the right soft key; the engine owns
                // the mode transition and the overlay follows it.
                ChromeInput::SoftRight => {
                    vec![ChromeAction::Engine(InputCommand::DismissNarrative)]
                }
                _ => Vec::new(),
            },
            ChromeScreen::List(list) => {
                let Some(snapshot) = snapshot else {
                    return Vec::new();
                };
                match input {
                    ChromeInput::Up => {
                        list.move_up(snapshot, save_available);
                        Vec::new()
                    }
                    ChromeInput::Down => {
                        list.move_down(snapshot, save_available);
                        Vec::new()
                    }
                    ChromeInput::SoftLeft if list.context == ListContext::Journal => {
                        self.close_window(ChromeScreen::List(ListChrome::pause_menu(wall_now)));
                        Vec::new()
                    }
                    ChromeInput::Fire | ChromeInput::SoftRight => {
                        // The added confirmations are authored words, and a
                        // raw archive carries no reading table to draw them:
                        // those builds keep the original direct actions
                        // rather than opening a dialog with a blank question.
                        // Only a pack that provably cannot word the dialog
                        // skips it; a pack-less flow (headless tests) keeps
                        // the guard.
                        let can_confirm = pack.is_none_or(|pack| pack.language().is_some());
                        match list.confirm(snapshot, save_available, !letov_easter_egg) {
                            ListEntryAction::Resume => {
                                self.show_screen(ChromeScreen::Playing);
                                vec![ChromeAction::Engine(InputCommand::Pause { paused: false })]
                            }
                            ListEntryAction::ToMainMenu
                                if can_confirm && !list.saved_this_visit =>
                            {
                                self.open_window(ChromeScreen::Confirmation(ConfirmationChrome {
                                    action: ConfirmationAction::MainMenu,
                                }));
                                Vec::new()
                            }
                            ListEntryAction::ToMainMenu => {
                                self.show_screen(ChromeScreen::MainMenu(MainMenuChrome::new()));
                                Vec::new()
                            }
                            ListEntryAction::SaveGame if can_confirm && save_available => {
                                self.open_window(ChromeScreen::Confirmation(ConfirmationChrome {
                                    action: ConfirmationAction::OverwriteSave,
                                }));
                                Vec::new()
                            }
                            ListEntryAction::SaveGame => {
                                list.saved_this_visit = true;
                                vec![ChromeAction::PersistSave]
                            }
                            ListEntryAction::LoadGame if can_confirm && !list.saved_this_visit => {
                                self.open_window(ChromeScreen::Confirmation(ConfirmationChrome {
                                    action: ConfirmationAction::LoadGame,
                                }));
                                Vec::new()
                            }
                            ListEntryAction::LoadGame => {
                                self.show_screen(ChromeScreen::Playing);
                                vec![
                                    ChromeAction::Engine(InputCommand::Pause { paused: false }),
                                    ChromeAction::RestoreSave,
                                ]
                            }
                            ListEntryAction::OpenSettings => {
                                self.open_window(ChromeScreen::Settings(SettingsChrome::open(
                                    wall_now,
                                )));
                                Vec::new()
                            }
                            ListEntryAction::OpenMap => {
                                self.show_screen(ChromeScreen::Playing);
                                vec![
                                    ChromeAction::Engine(InputCommand::Pause { paused: false }),
                                    ChromeAction::Engine(InputCommand::OpenMap),
                                ]
                            }
                            ListEntryAction::OpenJournal => {
                                self.open_window(ChromeScreen::List(ListChrome::journal(wall_now)));
                                Vec::new()
                            }
                            ListEntryAction::OpenInventory => {
                                if let (Some(pack), Some(_)) = (pack, snapshot.gameplay.as_ref()) {
                                    self.open_window(ChromeScreen::Inventory(
                                        EquipmentChrome::open(pack, &snapshot.inventory, wall_now),
                                    ));
                                }
                                Vec::new()
                            }
                            ListEntryAction::OpenCharacter => {
                                // `CharacterScreen.activate` is `return true;`;
                                // the flow-owned cursor persists.
                                self.open_window(ChromeScreen::Character);
                                Vec::new()
                            }
                            ListEntryAction::None if list.context == ListContext::Journal => {
                                self.close_window(ChromeScreen::List(ListChrome::pause_menu(
                                    wall_now,
                                )));
                                Vec::new()
                            }
                            _ => Vec::new(),
                        }
                    }
                    _ => Vec::new(),
                }
            }
            ChromeScreen::Playing => match mode {
                Some(PlayMode::Dialogue) => {
                    let monologue = snapshot.and_then(|snapshot| {
                        let gameplay = snapshot.gameplay.as_ref()?;
                        let view = snapshot.active_dialogue.as_ref()?;
                        hud::letov_monologue(pack?, gameplay, view, letov_easter_egg)
                    });
                    if let Some((speaker, lines)) = monologue {
                        return match input {
                            ChromeInput::Fire | ChromeInput::SoftRight => {
                                if dialogue.advance_easter_monologue(speaker, lines.len(), wall_now)
                                {
                                    vec![ChromeAction::Engine(InputCommand::DismissDialogue)]
                                } else {
                                    Vec::new()
                                }
                            }
                            _ => Vec::new(),
                        };
                    }
                    let view = snapshot.and_then(|snapshot| snapshot.active_dialogue.as_ref());
                    let choices = view
                        .filter(|view| !view.finished)
                        .map(|view| view.choices.as_slice())
                        .unwrap_or_default();
                    dialogue.normalize_choice(choices);
                    match input {
                        ChromeInput::Up => {
                            dialogue.move_choice(choices, -1);
                            Vec::new()
                        }
                        ChromeInput::Down => {
                            dialogue.move_choice(choices, 1);
                            Vec::new()
                        }
                        ChromeInput::Fire | ChromeInput::SoftRight => {
                            dialogue_advance_action(dialogue, view)
                        }
                        _ => Vec::new(),
                    }
                }
                Some(PlayMode::WorldMap) => match input {
                    ChromeInput::Left | ChromeInput::Up => {
                        vec![ChromeAction::Engine(InputCommand::MapNext)]
                    }
                    ChromeInput::Right | ChromeInput::Down => {
                        vec![ChromeAction::Engine(InputCommand::MapPrevious)]
                    }
                    ChromeInput::Fire | ChromeInput::SoftRight => {
                        vec![ChromeAction::Engine(InputCommand::OpenMap)]
                    }
                    _ => Vec::new(),
                },
                _ => match input {
                    ChromeInput::OpenPda
                        if snapshot.is_some_and(|snapshot| {
                            snapshot
                                .inventory
                                .iter()
                                .any(|item| item.item_type == stalker_engine::items::PDA)
                        }) =>
                    {
                        self.open_window(ChromeScreen::PdaMap(PdaMapChrome::default()));
                        Vec::new()
                    }
                    // The recovered left soft key: pause and open the menu.
                    ChromeInput::SoftLeft => {
                        self.show_screen(ChromeScreen::List(ListChrome::pause_menu(wall_now)));
                        vec![ChromeAction::Engine(InputCommand::Pause { paused: true })]
                    }
                    // The recovered right soft key: radio/map/toggle arm.
                    ChromeInput::SoftRight => {
                        vec![ChromeAction::Engine(InputCommand::OpenMap)]
                    }
                    ChromeInput::Fire => vec![ChromeAction::Engine(InputCommand::Fire)],
                    _ => Vec::new(),
                },
            },
        }
    }

    /// Draws the active chrome screen. During `Playing` the caller draws the
    /// HUD itself (it owns the `HudState`); this returns `false` then.
    ///
    /// This is `GameCanvas.paint`: whichever screen is active gets its
    /// `render`, so the repaint any activation posted is serviced here — on
    /// every exit path, including the one that hands the frame to the HUD.
    pub fn render_overlay(
        &mut self,
        surface: &mut Surface,
        pack: &ChromePack,
        snapshot: Option<&stalker_engine::GameSnapshot>,
        wall_now: i64,
    ) -> bool {
        self.render_overlay_with_save(surface, pack, false, snapshot, wall_now)
    }

    pub fn render_overlay_with_save(
        &mut self,
        surface: &mut Surface,
        pack: &ChromePack,
        save_available: bool,
        snapshot: Option<&stalker_engine::GameSnapshot>,
        wall_now: i64,
    ) -> bool {
        self.render_overlay_with_save_policy(
            surface,
            pack,
            save_available,
            true,
            snapshot,
            wall_now,
        )
    }

    fn render_overlay_with_save_policy(
        &mut self,
        surface: &mut Surface,
        pack: &ChromePack,
        save_available: bool,
        save_allowed: bool,
        snapshot: Option<&stalker_engine::GameSnapshot>,
        wall_now: i64,
    ) -> bool {
        let drawn = self.paint_active_screen(
            surface,
            pack,
            save_available,
            save_allowed,
            snapshot,
            wall_now,
        );
        self.repaint_pending = false;
        drawn
    }

    fn paint_active_screen(
        &mut self,
        surface: &mut Surface,
        pack: &ChromePack,
        save_available: bool,
        save_allowed: bool,
        snapshot: Option<&stalker_engine::GameSnapshot>,
        wall_now: i64,
    ) -> bool {
        // A screen the world opened during this frame's update paints now.
        self.sync_exchange_screen(snapshot, Some(pack), wall_now);
        match &mut self.screen {
            ChromeScreen::MainMenu(menu) => {
                menu.render(surface, pack, save_available);
                true
            }
            ChromeScreen::Narrative(narrative) => {
                let gameplay = snapshot.and_then(|snapshot| snapshot.gameplay.as_ref());
                // The engine consumed a dismissal (or a load skipped the
                // narrative outright): hand the frame back to the HUD.
                if gameplay.is_some_and(|gameplay| gameplay.mode != PlayMode::OpeningNarrative) {
                    self.show_screen(ChromeScreen::Playing);
                    return false;
                }
                let already_finished = narrative.finished;
                let finished = narrative.render(surface, pack, gameplay, wall_now);
                if finished && !already_finished {
                    // `Hud.openingNarrativeFinished`: the paint reports the
                    // scroll ran out; the next update consumes it.
                    self.pending_engine.push(InputCommand::DismissNarrative);
                }
                true
            }
            ChromeScreen::List(list) => {
                if let Some(snapshot) = snapshot {
                    list.render(
                        surface,
                        pack,
                        snapshot,
                        save_available,
                        save_allowed,
                        wall_now,
                    );
                }
                true
            }
            ChromeScreen::SoundConfirm => {
                render_sound_confirm(surface, pack);
                true
            }
            ChromeScreen::Confirmation(confirm) => {
                let warning = pack.language().map_or_else(
                    || match confirm.action {
                        ConfirmationAction::OverwriteSave => {
                            "The previous save will be overwritten. Continue?"
                        }
                        ConfirmationAction::MainMenu | ConfirmationAction::LoadGame => {
                            "Unsaved progress will be lost. Continue?"
                        }
                    },
                    |language| match confirm.action {
                        ConfirmationAction::OverwriteSave => {
                            language.saves.overwrite_save_warning.as_str()
                        }
                        ConfirmationAction::MainMenu | ConfirmationAction::LoadGame => {
                            language.saves.discard_progress_warning.as_str()
                        }
                    },
                );
                render_confirmation(surface, pack, ConfirmationQuestion::Message(warning));
                true
            }
            ChromeScreen::Settings(settings) => {
                let language_row = self.languages.len() > 1;
                settings.render(
                    surface,
                    pack,
                    self.settings,
                    self.fullscreen,
                    language_row,
                    self.save_transfer,
                    save_available,
                    wall_now,
                );
                true
            }
            ChromeScreen::Information(information) => {
                information.render(surface, pack);
                true
            }
            ChromeScreen::Inventory(equipment) => {
                match snapshot {
                    Some(snapshot) => equipment.render(
                        surface,
                        pack,
                        snapshot,
                        wall_now,
                        &mut self.carousel_context,
                    ),
                    None => {
                        surface.set_color(0);
                        surface.fill_rect(0, 0, WIDTH, HEIGHT);
                    }
                }
                true
            }
            ChromeScreen::PdaMap(map) => {
                render_pda_map(surface, Some(pack), snapshot, *map);
                true
            }
            ChromeScreen::Character => {
                match snapshot {
                    Some(snapshot) => self.character.render(surface, pack, snapshot),
                    None => {
                        surface.set_color(0);
                        surface.fill_rect(0, 0, WIDTH, HEIGHT);
                    }
                }
                true
            }
            ChromeScreen::Exchange(exchange) => {
                let shop = snapshot
                    .and_then(|snapshot| snapshot.gameplay.as_ref())
                    .and_then(|gameplay| gameplay.shop.clone());
                match (snapshot, shop) {
                    (Some(snapshot), Some(shop)) => {
                        exchange.render(surface, pack, snapshot, &shop, wall_now)
                    }
                    _ => {
                        surface.set_color(0);
                        surface.fill_rect(0, 0, WIDTH, HEIGHT);
                    }
                }
                true
            }
            ChromeScreen::Playing => false,
        }
    }
}

impl Default for PlayChrome {
    fn default() -> Self {
        Self::new()
    }
}

/// One chrome paint, shared by every host: `GameCanvas.paint` handing the
/// frame to `activeScreen.render`, with the in-game HUD as what the
/// `Playing` screen draws.
///
/// Hosts call this from their frame loop, and again — before routing an
/// input — whenever [`PlayChrome::repaint_pending`] is set. That second call
/// is `Canvas.serviceRepaints()`: it keeps a key from overtaking the paint
/// its own activation requested, which is the ordering MIDP's single
/// serialized event queue gives the original for free.
pub struct PlayChromeFrame<'a> {
    pub save_available: bool,
    /// Session-wide hidden-code latch; presentation derives its camp aliases
    /// directly from the audio director's single owner.
    pub letov_easter_egg: bool,
    pub snapshot: &'a stalker_engine::GameSnapshot,
    pub level_map: Option<&'a stalker_scene::LevelMap>,
    pub wall_now: i64,
}

pub fn paint_chrome(
    flow: &mut PlayChrome,
    surface: &mut Surface,
    pack: &ChromePack,
    hud_state: &mut hud::HudState,
    frame: &PlayChromeFrame<'_>,
) {
    surface.begin_frame();
    if !flow.render_overlay_with_save_policy(
        surface,
        pack,
        frame.save_available,
        !frame.letov_easter_egg,
        Some(frame.snapshot),
        frame.wall_now,
    ) {
        hud::render_hud(
            surface,
            pack,
            &hud::ChromeFrame {
                snapshot: frame.snapshot,
                level_map: frame.level_map,
                wall_now: frame.wall_now,
                letov_easter_egg: frame.letov_easter_egg,
            },
            hud_state,
        );
    }
}

/// Services an owed activation repaint before an input is routed.
///
/// Returns whether a paint ran. Hosts call this at the top of their chrome
/// input entry point; it is the browser's and the window's stand-in for the
/// device's serialized `repaint` → `keyPressed` ordering.
pub fn service_repaint(
    flow: &mut PlayChrome,
    surface: &mut Surface,
    pack: &ChromePack,
    hud_state: &mut hud::HudState,
    snapshot: &stalker_engine::GameSnapshot,
    level_map: Option<&stalker_scene::LevelMap>,
    wall_now: i64,
) -> bool {
    if !flow.repaint_pending() {
        return false;
    }
    paint_chrome(
        flow,
        surface,
        pack,
        hud_state,
        &PlayChromeFrame {
            save_available: false,
            letov_easter_egg: false,
            snapshot,
            level_map,
            wall_now,
        },
    );
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_stack_restores_exact_nested_parents() {
        let mut stack = WindowStack::default();
        let mut active = "root";
        stack.open(&mut active, "child");
        stack.open(&mut active, "grandchild");
        assert_eq!(active, "grandchild");
        stack.close(&mut active, "fallback");
        assert_eq!(active, "child");
        stack.close(&mut active, "fallback");
        assert_eq!(active, "root");
        stack.close(&mut active, "fallback");
        assert_eq!(active, "fallback");
    }

    #[test]
    fn main_menu_navigation_wraps_and_skips_continue() {
        let mut menu = MainMenuChrome::new();
        assert_eq!(menu.selected_index(false), 1);
        // Wrap from the last row back to the first *selectable* row.
        menu.select_index(4, false);
        menu.animation = -1;
        menu.move_next(false);
        assert_eq!(menu.selected_index(false), 1);
        menu.animation = -1;
        menu.move_previous(false);
        assert_eq!(
            menu.selected_index(false),
            4,
            "previous from New game wraps to About, the shipped last row"
        );
        assert_eq!(menu.selected_action(false), MenuEntryAction::About);
        let mut with_load = MainMenuChrome::new();
        with_load.move_next(true);
        assert_eq!(with_load.selected_action(true), MenuEntryAction::LoadSave);
    }

    #[test]
    fn inserting_load_preserves_the_startup_menu_action_and_animation() {
        let mut menu = MainMenuChrome::new();
        menu.selected_text = 24;
        menu.previous_text = 23;
        menu.animation = 2;
        assert_eq!(menu.selected_action(false), MenuEntryAction::Help);
        assert_eq!(menu.selected_action(true), MenuEntryAction::Help);
        assert_eq!(
            menu.selected_index(true),
            4,
            "Help moves past the inserted Load row"
        );
        assert_eq!(
            MainMenuChrome::items(true)
                .iter()
                .position(|&text| text == menu.previous_text),
            Some(3),
            "the outgoing Settings row moves too"
        );
        assert_eq!(menu.animation, 2, "the in-flight carousel is not reset");
    }

    #[test]
    fn inserting_load_repaints_the_active_startup_menu() {
        let mut flow = PlayChrome::new();
        flow.show_main_menu();
        flow.repaint_pending = false;

        flow.save_slot_changed(false, true);

        assert!(flow.repaint_pending());
        let ChromeScreen::MainMenu(menu) = &flow.screen else {
            panic!("save availability left the startup menu");
        };
        assert_eq!(menu.selected_action(true), MenuEntryAction::NewGame);
        assert_eq!(
            MainMenuChrome::items(true)[2],
            22,
            "Load Game was inserted after New Game"
        );
    }

    #[test]
    fn narrative_scrolls_then_finishes_on_the_fixed_clock() {
        let narrative = OpeningNarrative::begin(10_000);
        // 3 seconds are pre-elapsed; the hold lasts until started+6000.
        assert_eq!(narrative.started_at, 7_000);
        assert!(!narrative.finished);
    }

    /// The narrative is an engine mode: the flow keeps advancing the session
    /// under it, the right-soft skip goes to the engine as
    /// `DismissNarrative`, and the overlay leaves only when the mode does.
    #[test]
    fn the_narrative_flow_rides_the_engine_mode() {
        let mut flow = PlayChrome::new();
        let mut dialogue = crate::hud::DialogueChromeState::default();
        // Yes on the recovered boot confirm, then fire on "New game".
        flow.handle_input(ChromeInput::SoftRight, None, None, &mut dialogue, 0);
        let actions = flow.handle_input(ChromeInput::Fire, None, None, &mut dialogue, 0);
        assert_eq!(actions, vec![ChromeAction::StartNewGame]);
        assert!(matches!(flow.screen, ChromeScreen::Narrative(_)));
        assert!(
            flow.gameplay_active(),
            "the narrative mode's clocks run, so the session advances"
        );
        let actions = flow.handle_input(ChromeInput::SoftRight, None, None, &mut dialogue, 0);
        assert_eq!(
            actions,
            vec![ChromeAction::Engine(InputCommand::DismissNarrative)]
        );
        assert!(
            matches!(flow.screen, ChromeScreen::Narrative(_)),
            "the overlay follows the engine mode, not the key press"
        );
        assert!(flow.take_engine_commands().is_empty());
    }

    #[test]
    fn a_finished_dialogue_line_keeps_its_dismissal_press_actionable() {
        let view = stalker_engine::DialogueView {
            dialogue: stalker_content::DialogueId::new("terminal-test").unwrap(),
            phase: "0".to_owned(),
            node: stalker_content::EntityId::new("last-line").unwrap(),
            speech: vec![stalker_content::Speech {
                speaker: stalker_content::EntityId::new("npc").unwrap(),
                text: stalker_content::TextKey::new("terminal-line").unwrap(),
                span: stalker_content::SourceSpan {
                    start: 0,
                    end: 0,
                    line: 1,
                    column: 1,
                },
            }],
            choices: Vec::new(),
            finished: true,
        };
        let mut dialogue = crate::hud::DialogueChromeState::default();
        assert_eq!(
            dialogue_advance_action(&mut dialogue, Some(&view)),
            vec![ChromeAction::Engine(InputCommand::DialogueChoice {
                index: 0
            })],
            "the final Next press must reach the session's terminal close arm"
        );
    }

    /// The recovered boot flow: the ENABLE_SOUND confirmation on every boot
    /// while the stored setting is 1; "No" is the DISABLE_SOUND arm (write
    /// 0, save the record, open the menu); a stored 0 skips the question.
    #[test]
    fn the_boot_flow_asks_the_recovered_sound_confirm() {
        let mut flow = PlayChrome::new();
        assert!(matches!(flow.screen, ChromeScreen::SoundConfirm));
        let mut dialogue = crate::hud::DialogueChromeState::default();
        let actions = flow.handle_input(ChromeInput::SoftLeft, None, None, &mut dialogue, 0);
        assert_eq!(
            actions,
            vec![ChromeAction::PersistSettings {
                sound: false,
                vibration: true,
                aim_assist: false,
                auto_reload: false,
                recoil: true,
                auto_pickup: false,
                locale: String::new()
            }]
        );
        assert!(matches!(flow.screen, ChromeScreen::MainMenu(_)));
        assert_eq!(flow.settings, [0, 1, 0, 0, 1, 0]);

        let mut silent = PlayChrome::new();
        silent.set_settings(false, true, false, false, true, false);
        assert!(
            matches!(&silent.screen, ChromeScreen::MainMenu(_)),
            "a persisted sound-off record boots straight to the menu"
        );
        let mut asking = PlayChrome::new();
        asking.set_settings(true, false, false, false, true, false);
        assert!(
            matches!(asking.screen, ChromeScreen::SoundConfirm),
            "a persisted sound-on record re-asks, as the original does"
        );
    }

    /// The settings screen exposes host Fullscreen, Sound, and Aim Assist
    /// while keeping the dormant vibration bit intact in the persisted record.
    #[test]
    fn the_settings_screen_reuses_sound_and_fullscreen_without_exposing_vibra() {
        let mut flow = PlayChrome::new();
        let mut dialogue = crate::hud::DialogueChromeState::default();
        flow.set_settings(true, false, false, false, true, false);
        // Yes on the confirm; navigate New game -> Settings (text 23).
        flow.handle_input(ChromeInput::SoftRight, None, None, &mut dialogue, 0);
        flow.handle_input(ChromeInput::Right, None, None, &mut dialogue, 0);
        {
            let ChromeScreen::MainMenu(menu) = &flow.screen else {
                panic!("the confirm answered into the menu");
            };
            assert_eq!(menu.selected_action(false), MenuEntryAction::Settings);
        }
        assert!(flow
            .handle_input(ChromeInput::Fire, None, None, &mut dialogue, 0)
            .is_empty());
        assert!(matches!(flow.screen, ChromeScreen::Settings(_)));
        // Fullscreen leads because it is the immediate host presentation
        // choice, in the same position in main-menu and pause-menu Settings.
        let actions = flow.handle_input(ChromeInput::Fire, None, None, &mut dialogue, 0);
        assert_eq!(
            actions,
            vec![ChromeAction::SetFullscreen { fullscreen: true }]
        );
        // Sound follows and still applies live.
        flow.handle_input(ChromeInput::Down, None, None, &mut dialogue, 0);
        let actions = flow.handle_input(ChromeInput::Fire, None, None, &mut dialogue, 0);
        assert_eq!(
            actions,
            vec![ChromeAction::ApplySettings {
                sound: false,
                vibration: false,
                aim_assist: false,
                auto_reload: false,
                recoil: true,
                auto_pickup: false,
            }]
        );
        // With no language selector, the Gameplay row follows Sound. It opens
        // a subwindow rather than toggling anything, and the two gameplay
        // rules live inside it: aim assist first, then auto reload.
        flow.handle_input(ChromeInput::Down, None, None, &mut dialogue, 0);
        assert!(flow
            .handle_input(ChromeInput::SoftRight, None, None, &mut dialogue, 0)
            .is_empty());
        assert!(matches!(
            flow.screen,
            ChromeScreen::Settings(ref settings)
                if settings.context() == SettingsContext::Gameplay
        ));
        let actions = flow.handle_input(ChromeInput::SoftRight, None, None, &mut dialogue, 0);
        assert_eq!(
            actions,
            vec![ChromeAction::ApplySettings {
                sound: false,
                vibration: false,
                aim_assist: true,
                auto_reload: false,
                recoil: true,
                auto_pickup: false,
            }]
        );
        // Auto reload sits beside it and starts off.
        flow.handle_input(ChromeInput::Down, None, None, &mut dialogue, 0);
        let actions = flow.handle_input(ChromeInput::SoftRight, None, None, &mut dialogue, 0);
        assert_eq!(
            actions,
            vec![ChromeAction::ApplySettings {
                sound: false,
                vibration: false,
                aim_assist: true,
                auto_reload: true,
                recoil: true,
                auto_pickup: false,
            }]
        );
        // The back key returns to the settings list without persisting, and
        // the cursor is on the Gameplay row that opened the subwindow.
        assert!(flow
            .handle_input(ChromeInput::SoftLeft, None, None, &mut dialogue, 0)
            .is_empty());
        assert!(matches!(
            flow.screen,
            ChromeScreen::Settings(ref settings)
                if settings.context() == SettingsContext::Device
        ));
        // The next DOWN wraps to Fullscreen. Pass it to Sound and restore the
        // sound bit; Vibra remains hidden and unchanged.
        flow.handle_input(ChromeInput::Down, None, None, &mut dialogue, 0);
        flow.handle_input(ChromeInput::Down, None, None, &mut dialogue, 0);
        let actions = flow.handle_input(ChromeInput::SoftRight, None, None, &mut dialogue, 0);
        assert_eq!(
            actions,
            vec![ChromeAction::ApplySettings {
                sound: true,
                vibration: false,
                aim_assist: true,
                auto_reload: true,
                recoil: true,
                auto_pickup: false,
            }]
        );
        // Back persists the record and returns to the menu.
        let actions = flow.handle_input(ChromeInput::SoftLeft, None, None, &mut dialogue, 0);
        assert_eq!(
            actions,
            vec![ChromeAction::PersistSettings {
                sound: true,
                vibration: false,
                aim_assist: true,
                auto_reload: true,
                recoil: true,
                auto_pickup: false,
                locale: String::new()
            }]
        );
        let ChromeScreen::MainMenu(menu) = &flow.screen else {
            panic!("settings did not return to the menu");
        };
        assert_eq!(
            menu.selected_action(false),
            MenuEntryAction::Settings,
            "leaving settings returns to the menu row that opened it"
        );
        assert_eq!(flow.settings, [1, 0, 1, 1, 1, 0]);
    }

    #[test]
    fn browser_save_transfer_is_a_contiguous_valueless_settings_group() {
        assert_eq!(
            settings_row_y(4) - settings_row_y(3),
            LIST_ROW_HEIGHT,
            "the first save action directly follows the last value row"
        );

        let mut flow = PlayChrome::new();
        flow.set_settings(false, true, false, false, true, false);
        flow.set_save_transfer(true);
        flow.show_main_menu();
        let ChromeScreen::MainMenu(menu) = &mut flow.screen else {
            panic!("the main menu opens");
        };
        menu.select_index(2, false); // Settings
        let mut dialogue = crate::hud::DialogueChromeState::default();
        assert!(flow
            .handle_input_with_save(ChromeInput::Fire, false, None, None, &mut dialogue, 0,)
            .is_empty());
        assert_eq!(flow.settings_row_count(), 5);

        // Fullscreen, Sound, Aim Assist, then Upload Save.
        for _ in 0..3 {
            flow.handle_input_with_save(ChromeInput::Down, false, None, None, &mut dialogue, 0);
        }
        assert_eq!(
            flow.handle_input_with_save(ChromeInput::Fire, false, None, None, &mut dialogue, 0,),
            vec![ChromeAction::UploadSave]
        );

        // Download is visible but inert without a slot, then activates once
        // the host reports that its slot exists.
        flow.handle_input_with_save(ChromeInput::Down, false, None, None, &mut dialogue, 0);
        assert!(flow
            .handle_input_with_save(ChromeInput::Fire, false, None, None, &mut dialogue, 0,)
            .is_empty());
        assert_eq!(
            flow.handle_input_with_save(ChromeInput::Fire, true, None, None, &mut dialogue, 0,),
            vec![ChromeAction::DownloadSave]
        );
    }

    #[test]
    fn pause_menu_only_inserts_load_when_the_slot_exists() {
        let snapshot = empty_snapshot();
        let mut list = ListChrome::pause_menu(0);
        assert_eq!(
            visible_pause_menu_rows(false).collect::<Vec<_>>(),
            vec![
                PauseMenuRow::Resume,
                PauseMenuRow::SaveGame,
                PauseMenuRow::Inventory,
                PauseMenuRow::Character,
                PauseMenuRow::Map,
                PauseMenuRow::Journal,
                PauseMenuRow::Settings,
                PauseMenuRow::ToMainMenu,
            ]
        );
        list.move_down(&snapshot, false);
        assert_eq!(list.selected, 1);
        assert_eq!(
            list.confirm(&snapshot, false, true),
            ListEntryAction::SaveGame
        );
        list.move_down(&snapshot, false);
        assert_eq!(
            list.confirm(&snapshot, false, true),
            ListEntryAction::OpenInventory,
            "Load Game is absent until the one slot exists"
        );
        list.selected = 2;
        assert_eq!(
            list.confirm(&snapshot, true, true),
            ListEntryAction::LoadGame
        );
    }

    #[test]
    fn pause_save_rows_operate_the_hosts_single_slot() {
        let snapshot = empty_snapshot();
        let mut dialogue = crate::hud::DialogueChromeState::default();
        let mut flow = PlayChrome::new();
        flow.screen = ChromeScreen::List(ListChrome::pause_menu(0));
        let ChromeScreen::List(list) = &mut flow.screen else {
            unreachable!()
        };
        list.selected = 1;
        assert_eq!(
            flow.handle_input(ChromeInput::Fire, Some(&snapshot), None, &mut dialogue, 0,),
            vec![ChromeAction::PersistSave]
        );
        flow.save_slot_changed(false, true);

        let ChromeScreen::List(list) = &mut flow.screen else {
            panic!("saving keeps the pause list open")
        };
        assert_eq!(list.selected, 1, "inserting Load keeps Save selected");
        list.move_down(&snapshot, true);
        assert_eq!(
            flow.handle_input_with_save(
                ChromeInput::Fire,
                true,
                Some(&snapshot),
                None,
                &mut dialogue,
                0,
            ),
            vec![
                ChromeAction::Engine(InputCommand::Pause { paused: false }),
                ChromeAction::RestoreSave,
            ]
        );
        assert!(matches!(flow.screen, ChromeScreen::Playing));
    }

    #[test]
    fn letov_easter_egg_greys_and_disables_pause_saving() {
        let snapshot = empty_snapshot();
        assert!(!PauseMenuRow::SaveGame.enabled(&snapshot, false, false));

        let mut dialogue = crate::hud::DialogueChromeState::default();
        let mut flow = PlayChrome::new();
        flow.screen = ChromeScreen::List(ListChrome::pause_menu(0));
        let ChromeScreen::List(list) = &mut flow.screen else {
            unreachable!()
        };
        list.selected = 1;
        assert_eq!(
            list.confirm(&snapshot, false, false),
            ListEntryAction::None,
            "the grey Save Game row cannot be confirmed"
        );
        assert!(flow
            .handle_input_with_easter(
                ChromeInput::Fire,
                false,
                true,
                Some(&snapshot),
                None,
                &mut dialogue,
                0,
            )
            .is_empty());
    }

    #[test]
    fn destructive_pause_routes_warn_and_allow_backoff_until_this_visit_saves() {
        let snapshot = empty_snapshot();
        let mut dialogue = crate::hud::DialogueChromeState::default();
        let mut flow = PlayChrome::new();
        flow.screen = ChromeScreen::List(ListChrome::pause_menu(0));
        flow.save_slot_changed(false, true);

        let ChromeScreen::List(list) = &mut flow.screen else {
            unreachable!()
        };
        list.selected = 8;
        assert_eq!(
            list.confirm(&snapshot, true, true),
            ListEntryAction::ToMainMenu
        );

        assert!(flow
            .handle_input_with_save(
                ChromeInput::Fire,
                true,
                Some(&snapshot),
                None,
                &mut dialogue,
                0,
            )
            .is_empty());
        assert!(matches!(
            flow.screen,
            ChromeScreen::Confirmation(ConfirmationChrome {
                action: ConfirmationAction::MainMenu
            })
        ));
        assert!(flow
            .handle_input_with_save(
                ChromeInput::SoftLeft,
                true,
                Some(&snapshot),
                None,
                &mut dialogue,
                0,
            )
            .is_empty());
        assert!(matches!(
            flow.screen,
            ChromeScreen::List(ListChrome { selected: 8, .. })
        ));
        flow.handle_input_with_save(
            ChromeInput::Fire,
            true,
            Some(&snapshot),
            None,
            &mut dialogue,
            0,
        );
        flow.handle_input_with_save(
            ChromeInput::SoftRight,
            true,
            Some(&snapshot),
            None,
            &mut dialogue,
            0,
        );
        let ChromeScreen::MainMenu(menu) = &mut flow.screen else {
            panic!("confirming the warning did not open the main menu")
        };
        menu.move_next(true);
        assert_eq!(menu.selected_action(true), MenuEntryAction::LoadSave);
        assert_eq!(
            flow.handle_input_with_save(
                ChromeInput::Fire,
                true,
                Some(&snapshot),
                None,
                &mut dialogue,
                0,
            ),
            vec![
                ChromeAction::Engine(InputCommand::Pause { paused: false }),
                ChromeAction::RestoreSave,
            ]
        );
        assert!(matches!(flow.screen, ChromeScreen::Playing));

        // Clicking Save inside this concrete pause-menu visit suppresses the
        // warning for its later destructive action.
        flow.screen = ChromeScreen::List(ListChrome::pause_menu(0));
        let ChromeScreen::List(list) = &mut flow.screen else {
            unreachable!()
        };
        list.selected = 1;
        assert_eq!(
            flow.handle_input_with_save(
                ChromeInput::Fire,
                false,
                Some(&snapshot),
                None,
                &mut dialogue,
                0,
            ),
            vec![ChromeAction::PersistSave]
        );
        flow.save_slot_changed(false, true);
        let ChromeScreen::List(list) = &mut flow.screen else {
            unreachable!()
        };
        list.selected = 8;
        flow.handle_input_with_save(
            ChromeInput::Fire,
            true,
            Some(&snapshot),
            None,
            &mut dialogue,
            0,
        );
        assert!(matches!(flow.screen, ChromeScreen::MainMenu(_)));
    }

    #[test]
    fn saving_over_an_existing_slot_requires_confirmation() {
        let snapshot = empty_snapshot();
        let mut dialogue = crate::hud::DialogueChromeState::default();
        let mut flow = PlayChrome::new();
        flow.screen = ChromeScreen::List(ListChrome::pause_menu(0));
        let ChromeScreen::List(list) = &mut flow.screen else {
            unreachable!()
        };
        list.selected = 1;

        assert!(flow
            .handle_input_with_save(
                ChromeInput::Fire,
                true,
                Some(&snapshot),
                None,
                &mut dialogue,
                0,
            )
            .is_empty());
        assert!(matches!(
            flow.screen,
            ChromeScreen::Confirmation(ConfirmationChrome {
                action: ConfirmationAction::OverwriteSave
            })
        ));
        assert_eq!(
            flow.handle_input_with_save(
                ChromeInput::SoftRight,
                true,
                Some(&snapshot),
                None,
                &mut dialogue,
                0,
            ),
            vec![ChromeAction::PersistSave]
        );
        assert!(matches!(
            flow.screen,
            ChromeScreen::List(ListChrome {
                selected: 1,
                saved_this_visit: true,
                ..
            })
        ));
    }

    #[test]
    fn inserting_load_preserves_the_pause_menu_action() {
        let mut flow = PlayChrome::new();
        flow.screen = ChromeScreen::List(ListChrome::pause_menu(0));
        let ChromeScreen::List(list) = &mut flow.screen else {
            unreachable!()
        };
        list.selected = 2;
        assert_eq!(
            visible_pause_menu_rows(false).nth(list.selected),
            Some(PauseMenuRow::Inventory)
        );

        flow.save_slot_changed(false, true);

        let ChromeScreen::List(list) = &flow.screen else {
            unreachable!()
        };
        assert_eq!(
            visible_pause_menu_rows(true).nth(list.selected),
            Some(PauseMenuRow::Inventory)
        );
        assert_eq!(
            list.selected, 3,
            "Inventory moves past the inserted Load row"
        );
    }

    #[test]
    fn list_viewport_scrolls_the_selected_pause_row_into_view() {
        let rows = (0..PAUSE_MENU_ROWS.len())
            .map(|index| (LIST_ROW_HEIGHT * index as i32, LIST_ROW_HEIGHT))
            .collect::<Vec<_>>();
        let map_offset = selected_row_scroll_offset(7, &rows, CONTENT_HEIGHT);
        let journal_offset = selected_row_scroll_offset(8, &rows, CONTENT_HEIGHT);
        assert!(journal_offset < map_offset);
        let (top, height) = rows[8];
        assert_eq!(top + height + journal_offset, CONTENT_HEIGHT);
    }

    #[test]
    fn every_settings_row_fits_without_scrolling() {
        let rows = visible_settings_rows(true, true).collect::<Vec<_>>();
        assert_eq!(rows.last(), Some(&SettingsRowKind::DownloadSave));
        let last_glyph_bottom = settings_row_y(rows.len() - 1) + UI_LINE_HEIGHT;
        assert!(
            last_glyph_bottom <= CONTENT_Y + CONTENT_HEIGHT,
            "the final settings row must fit without a scroll offset"
        );
    }

    #[test]
    fn list_scrollbar_tracks_each_selected_item() {
        for item_count in [8, 9] {
            let thumbs = (0..item_count)
                .map(|selected| {
                    FramedScrollbar::for_elements(selected, item_count)
                        .thumb()
                        .expect("a multi-row list has a thumb")
                })
                .collect::<Vec<_>>();
            let thumb_height = thumbs[0].1;
            assert_eq!(
                thumb_height,
                SCROLLBAR_TRACK_HEIGHT / i32::try_from(item_count).unwrap()
            );
            assert_eq!(thumbs[0].0, 0);
            assert_eq!(
                thumbs[item_count - 1].0,
                SCROLLBAR_TRACK_HEIGHT - thumb_height
            );
            assert!(
                thumbs.windows(2).all(|pair| pair[0].0 < pair[1].0),
                "every selected row must move the thumb: {thumbs:?}"
            );
        }
        assert_eq!(FramedScrollbar::for_elements(0, 1).thumb(), None);
    }

    #[test]
    fn help_scrollbar_uses_the_same_widget_with_line_steps() {
        let top = FramedScrollbar::for_wrapped_lines(10, 25, 125, 0);
        let bottom = FramedScrollbar::for_wrapped_lines(10, 25, 125, 135);
        assert_eq!(top.thumb().expect("help overflows").0, 0);
        let (_, thumb_height) = bottom.thumb().expect("help overflows");
        assert_eq!(
            bottom.thumb().unwrap().0,
            SCROLLBAR_TRACK_HEIGHT - thumb_height
        );
    }

    /// Without a save, the recovered inventory pair follows Save Game.
    #[test]
    fn pause_rows_route_to_the_recovered_inventory_screens() {
        let snapshot = empty_snapshot();
        let mut list = ListChrome::pause_menu(0);
        list.selected = 2;
        assert_eq!(
            list.confirm(&snapshot, false, true),
            ListEntryAction::OpenInventory
        );
        list.selected = 3;
        assert_eq!(
            list.confirm(&snapshot, false, true),
            ListEntryAction::OpenCharacter
        );
    }

    #[test]
    fn pause_settings_reuses_the_shared_widget_and_restores_its_list_cursor() {
        let snapshot = empty_snapshot();
        let mut dialogue = crate::hud::DialogueChromeState::default();
        let mut flow = PlayChrome::new();
        flow.screen = ChromeScreen::List(ListChrome::pause_menu(0));
        if let ChromeScreen::List(list) = &mut flow.screen {
            // No save slot: Settings is the penultimate row, immediately
            // before the destructive Main Menu destination.
            list.selected = 6;
        }
        assert!(flow
            .handle_input(ChromeInput::Fire, Some(&snapshot), None, &mut dialogue, 0,)
            .is_empty());
        assert!(matches!(flow.screen, ChromeScreen::Settings(_)));

        // It is the same widget as the startup-menu path, with Fullscreen
        // first in both contexts.
        assert_eq!(
            flow.handle_input(ChromeInput::Fire, Some(&snapshot), None, &mut dialogue, 0),
            vec![ChromeAction::SetFullscreen { fullscreen: true }]
        );
        flow.handle_input(
            ChromeInput::SoftLeft,
            Some(&snapshot),
            None,
            &mut dialogue,
            0,
        );
        assert!(matches!(
            flow.screen,
            ChromeScreen::List(ListChrome { selected: 6, .. })
        ));
    }

    /// The character cursor persists across opens: Java constructs the
    /// screen once and `activate` is `return true;`, so leaving through the
    /// pause menu and re-entering finds the last selected attribute.
    #[test]
    fn the_character_cursor_persists_across_opens() {
        let mut flow = PlayChrome::new();
        let mut dialogue = crate::hud::DialogueChromeState::default();
        let snapshot = empty_snapshot();
        flow.screen = ChromeScreen::List(ListChrome::pause_menu(0));
        if let ChromeScreen::List(list) = &mut flow.screen {
            list.selected = 3;
        }
        flow.handle_input(ChromeInput::Fire, Some(&snapshot), None, &mut dialogue, 0);
        assert!(matches!(flow.screen, ChromeScreen::Character));
        // DOWN selects health; SOFT_LEFT asks the recovered upgrade.
        flow.handle_input(ChromeInput::Down, Some(&snapshot), None, &mut dialogue, 0);
        let actions = flow.handle_input(
            ChromeInput::SoftLeft,
            Some(&snapshot),
            None,
            &mut dialogue,
            0,
        );
        assert_eq!(
            actions,
            vec![ChromeAction::UpgradeAttribute { attribute_index: 1 }]
        );
        // Back restores the exact pause window that opened Character, so its
        // cursor remains on the Character row, and the character window's own
        // attribute cursor survives too.
        flow.handle_input(
            ChromeInput::SoftRight,
            Some(&snapshot),
            None,
            &mut dialogue,
            0,
        );
        assert!(matches!(
            &flow.screen,
            ChromeScreen::List(list) if list.selected == 3
        ));
        flow.screen = ChromeScreen::Character;
        assert_eq!(
            flow.character.selected_attribute_index, 1,
            "the cursor survived the round trip"
        );
    }

    /// Help and About route to the recovered InformationScreen contexts and
    /// the MENU_1 key returns to the menu.
    #[test]
    fn help_and_about_open_the_information_screen() {
        let mut flow = PlayChrome::new();
        let mut dialogue = crate::hud::DialogueChromeState::default();
        flow.handle_input(ChromeInput::SoftRight, None, None, &mut dialogue, 0);
        // The recovered `moveNext` refuses a second step while a forward
        // slide is still running, and only a paint finishes one — so the row
        // is selected directly here rather than by repeated key presses.
        // Row 3 of the without-load menu is HELP_24.
        {
            let ChromeScreen::MainMenu(menu) = &mut flow.screen else {
                panic!("the confirm answered into the menu");
            };
            menu.select_index(3, false);
            assert_eq!(menu.selected_action(false), MenuEntryAction::Help);
        }
        flow.handle_input(ChromeInput::Fire, None, None, &mut dialogue, 0);
        assert!(matches!(
            &flow.screen,
            ChromeScreen::Information(information)
                if information.context == information_context::HELP
        ));
        assert!(
            !flow.gameplay_active(),
            "the information screen never advances the session"
        );
        // MENU_1 (right soft) returns to the menu; About sits one row on.
        flow.handle_input(ChromeInput::SoftRight, None, None, &mut dialogue, 0);
        let ChromeScreen::MainMenu(menu) = &flow.screen else {
            panic!("Help did not return to the menu");
        };
        assert_eq!(
            menu.selected_action(false),
            MenuEntryAction::Help,
            "leaving Help returns to the Help row"
        );
        {
            let ChromeScreen::MainMenu(menu) = &mut flow.screen else {
                panic!("the information screen returned to the menu");
            };
            menu.select_index(4, false);
            assert_eq!(menu.selected_action(false), MenuEntryAction::About);
        }
        flow.handle_input(ChromeInput::Fire, None, None, &mut dialogue, 0);
        assert!(matches!(
            &flow.screen,
            ChromeScreen::Information(information)
                if information.context == information_context::ABOUT
        ));
        flow.handle_input(ChromeInput::SoftRight, None, None, &mut dialogue, 0);
        let ChromeScreen::MainMenu(menu) = &flow.screen else {
            panic!("About did not return to the menu");
        };
        assert_eq!(
            menu.selected_action(false),
            MenuEntryAction::About,
            "leaving About returns to the About row"
        );
    }

    fn empty_snapshot() -> stalker_engine::GameSnapshot {
        stalker_engine::GameSnapshot {
            content_fingerprint: stalker_content::ContentFingerprint([0; 32]),
            now_milliseconds: 0,
            random_state: 0,
            paused: false,
            flags: Default::default(),
            dialogue_phases: Default::default(),
            inventory: Default::default(),
            next_inventory_item_id: 1,
            quest_items: Default::default(),
            money: 0,
            attributes: Default::default(),
            entity_triggers: Default::default(),
            unlocked_locations: Default::default(),
            closed_locations: Default::default(),
            repeatable_locations: Default::default(),
            pending_travel_location: None,
            pending_encounter: None,
            ending_triggered: false,
            level: None,
            gameplay: None,
            entities: Vec::new(),
            active_dialogue: None,
        }
    }

    #[test]
    fn the_pda_shortcut_requires_the_carried_device_and_returns_to_play() {
        let mut flow = PlayChrome::new();
        flow.screen = ChromeScreen::Playing;
        let mut dialogue = crate::hud::DialogueChromeState::default();
        let mut snapshot = empty_snapshot();

        assert!(flow
            .handle_input(
                ChromeInput::OpenPda,
                Some(&snapshot),
                None,
                &mut dialogue,
                0,
            )
            .is_empty());
        assert!(matches!(flow.screen, ChromeScreen::Playing));

        snapshot
            .inventory
            .push(stalker_engine::items::InventoryItem {
                id: stalker_engine::items::InventoryItemId(1),
                item_type: stalker_engine::items::PDA,
            });
        flow.handle_input(
            ChromeInput::OpenPda,
            Some(&snapshot),
            None,
            &mut dialogue,
            0,
        );
        assert!(matches!(flow.screen, ChromeScreen::PdaMap(_)));

        flow.handle_input(
            ChromeInput::SoftRight,
            Some(&snapshot),
            None,
            &mut dialogue,
            0,
        );
        assert!(matches!(flow.screen, ChromeScreen::Playing));
    }
}
