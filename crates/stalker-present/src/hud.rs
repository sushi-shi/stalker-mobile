//! The recovered in-game presentation (`Hud`), drawn on the shared surface.
//!
//! Every coordinate, color, and timing rule follows the reviewed named Java
//! with N70 bytecode as authority. State the engine deliberately does not
//! simulate — the muzzle-flash pending latch, the 500 ms damage-overlay
//! window, the money notification — is reconstructed here from the engine's
//! public events and snapshots ([`HudState::observe`]); everything else reads
//! the `GameplayState` fields directly.
//!
//! Known approximations (documented, not hidden):
//! - The radio-speaker auto-scroll is paint-counted in the original and thus
//!   device-speed dependent; the modern hosts use a stable 10-paint/s N70
//!   presentation cadence.
//!
//! The money notification starts from the engine's `MoneyNotification` event
//! (`startMoneyNotification` semantics) and expires in the recovered unit —
//! paint frames counted against `PlatformUtil.recordFrame`'s measured FPS,
//! byte wrap included. `World.thirdPersonTransitionActive` is engine state
//! and hides the weapon/reticle layer exactly as `Hud.render` gates it.

use std::collections::VecDeque;

use stalker_engine::locations::{location_name, MAP_LOCATION_ORDER};
use stalker_engine::{
    nearby_usable_connection_index, DialogueView, GameEvent, GameSnapshot, GameplayState, PlayMode,
};
use stalker_scene::LevelMap;

use crate::pack::ChromePack;
use crate::sprites::{
    composite_height, composite_id, composite_part_bounds, composite_width, draw_composite,
    draw_sprite, sprite_id,
};
use crate::surface::Surface;
use crate::text::{
    draw_glyph_run, draw_text, draw_unsigned_integer, draw_wrapped_text, key_slot,
    measure_glyphs_with_cell_spacing, measure_text_with_cell_spacing, text_glyphs_signed,
    unsigned_decimal_glyphs, wrap_text, NEWLINE_GLYPH, SPACE_GLYPH,
};
use crate::{FAITHFUL_LOGICAL_HEIGHT as HEIGHT_U32, FAITHFUL_LOGICAL_WIDTH as WIDTH_U32};

const WIDTH: i32 = WIDTH_U32 as i32;
const HEIGHT: i32 = HEIGHT_U32 as i32;

/// The ledger text ids the HUD draws (`TextId`).
pub mod text_id {
    pub const LEFT_SOFT_MENU: usize = 1;
    pub const MAP: usize = 38;
    pub const PLAYER_LEVEL: usize = 39;
    pub const LOADING: usize = 41;
    pub const MONEY_SYMBOL: usize = 66;
    pub const TO_BE: usize = 368;
    pub const CONTINUED: usize = 369;
    pub const YOU_ARE_KILLED: usize = 370;
    pub const SKIP: usize = 371;
    pub const AMMO_SEPARATOR: usize = 377;
    pub const PERIMETER_IS_LEFT_BEHIND: usize = 378;
    pub const PLACE_OF_ACCIDENT: usize = 385;
    pub const CAMP: usize = 386;
    pub const RADIO_NAME: usize = 387;
    pub const RADIO_SOFT: usize = 388;
    pub const WEAPON_TOGGLE: usize = 389;
    pub const MAP_CONFIRM: usize = 390;
}

/// `Hud.dialogueOptionsTopY` / `dialogueOptionsBottomY`.
const DIALOGUE_OPTIONS_TOP_Y: i32 = HEIGHT / 2 + 6;
const DIALOGUE_OPTIONS_BOTTOM_Y: i32 = DIALOGUE_OPTIONS_TOP_Y + 66;
/// `Hud.mapLabelWidth`.
const MAP_LABEL_WIDTH: i32 = WIDTH / 2;

/// `dialogueSpeakerTextId`: speaker/trigger code to the name ledger slot.
pub fn speaker_text_id(code: i16) -> Option<usize> {
    Some(match code {
        4 => 340,  // wonk
        5 => 339,  // fence
        6 => 337,  // rusty
        7 => 338,  // galosh
        8 => 343,  // mole
        9 => 345,  // parent
        10 => 344, // muzzle
        11 => 348, // gutalin
        12 => 350, // hose
        13 => 349, // belomor
        14 => 351, // kainazovskiy
        15 => 342, // coward
        16 => 341, // whistler
        17 => 347, // manikovskiy
        18 => 346, // cap
        19 => 352, // kobold
        20 => 353, // ghost
        21 => 387, // radio
        _ => return None,
    })
}

/// The engine's dialogue speakers are entity names; the recovered HUD needs
/// the same ledger slots `currentDialogueSpeakerTextId` selects.
pub fn speaker_name_text_id(name: &str) -> Option<usize> {
    speaker_code(name).and_then(speaker_text_id)
}

fn speaker_code(name: &str) -> Option<i16> {
    Some(match name {
        "wonk" => 4,
        "fence" => 5,
        "rusty" => 6,
        "galosh" => 7,
        "mole" => 8,
        "parent" => 9,
        "muzzle" => 10,
        "gutalin" => 11,
        "hose" => 12,
        "belomor" => 13,
        "kainazovskiy" => 14,
        "coward" => 15,
        "whistler" => 16,
        "manikovskiy" => 17,
        "cap" => 18,
        "kobold" => 19,
        "ghost" => 20,
        "radio" => 21,
        _ => return None,
    })
}

enum SpeakerLabel {
    Ledger(usize),
    Runtime(Vec<i8>),
}

impl SpeakerLabel {
    fn width(&self, pack: &ChromePack) -> i32 {
        match self {
            Self::Ledger(text_id) => {
                measure_text_with_cell_spacing(&pack.data.text, pack.font(0), *text_id)
            }
            Self::Runtime(glyphs) => {
                measure_glyphs_with_cell_spacing(pack.baseline_font(0), glyphs)
            }
        }
    }

    fn draw(&self, surface: &mut Surface, pack: &ChromePack, x: i32, y: i32) {
        match self {
            Self::Ledger(text_id) => {
                draw_text(surface, &pack.data.text, pack.font(0), *text_id, x, y, 0)
            }
            Self::Runtime(glyphs) => {
                draw_glyph_run(surface, pack.baseline_font(0), glyphs, x, y, 0)
            }
        }
    }
}

fn speaker_label(
    pack: &ChromePack,
    gameplay: &GameplayState,
    code: i16,
    letov_easter_egg: bool,
) -> Option<SpeakerLabel> {
    if let Some(glyphs) = letov_camp_alias(gameplay.current_location, code, letov_easter_egg)
        .and_then(|name| pack.encode_baseline(name).ok())
    {
        return Some(SpeakerLabel::Runtime(glyphs));
    }
    speaker_text_id(code).map(SpeakerLabel::Ledger)
}

fn letov_camp_alias(current_location: i32, code: i16, active: bool) -> Option<&'static str> {
    if !active || current_location != 1 {
        return None;
    }
    match code {
        7 => Some("Рябинов"),
        5 => Some("Махно"),
        4 => Some("Селиванов"),
        6 => Some("Летов"),
        _ => None,
    }
}

const MAKHNO_LINES: [&str; 4] = [
    "Мы вышли за рамки людских представлений",
    "И даже представить себе не могли",
    "Что выше всех горестей, бед и мучений",
    "Мы будем под слоем промёрзшей земли",
];

const RYABINOV_LINES: [&str; 8] = [
    "Мы будем пить шампанское",
    "Мы будем жрать бананы",
    "Мы будем помидоры",
    "Мы будем огурцы",
    "Мы будем разноцветные",
    "Мы будем все как тапочки",
    "Мы будущие, будущие",
    "На долгие года.",
];

const SELIVANOV_LINES: [&str; 8] = [
    "Flying home, flying home",
    "To the land that you once have known",
    "To the peace that once was true",
    "For a little girl like you",
    "Flying home, flying home",
    "From the world that is made of stone",
    "Till your heart is light and free",
    "Like it once was meant to be",
];

const LETOV_LINES: [&str; 3] = [
    "Словно целый мир, словно снежный ком",
    "Словно напрямик, наугад, напролом",
    "Словно навсегда, словно безвозвратно",
];

/// The first-camp speakers receive optional monologues after
/// the hidden menu code. Their dialogue graphs remain mounted but unadvanced;
/// presentation owns only the current lyric line.
pub(crate) fn letov_monologue(
    gameplay: &GameplayState,
    view: &DialogueView,
    active: bool,
) -> Option<(i16, &'static [&'static str])> {
    if !active || gameplay.current_location != 1 {
        return None;
    }
    let code = view
        .speech
        .last()
        .and_then(|speech| speaker_code(speech.speaker.as_str()))?;
    match code {
        7 => Some((code, &RYABINOV_LINES)),
        5 => Some((code, &MAKHNO_LINES)),
        4 => Some((code, &SELIVANOV_LINES)),
        6 => Some((code, &LETOV_LINES)),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Stateless derivations from the engine's public gameplay state.
// ---------------------------------------------------------------------------

/// `World.findNearbyDialogueTrigger()`, evaluated statelessly: the first
/// interactive inside the aim window with a live trigger code.
pub fn nearby_dialogue_trigger(gameplay: &GameplayState) -> Option<usize> {
    let codes = gameplay
        .interactive_trigger_codes
        .get(gameplay.current_section)?;
    codes.iter().enumerate().find_map(|(index, code)| {
        (gameplay.interactives.inside_aim.get(index).copied() == Some(true)
            && *code != stalker_engine::items::trigger_code::NONE)
            .then_some(index)
    })
}

/// `Hud.interactionLockVisible` as `updateNearbyConnections` computes it: the
/// last inside-aim connection decides, gated on the cleared/no-enemies rule.
pub fn interaction_lock_visible(gameplay: &GameplayState) -> bool {
    let cleared = gameplay
        .cleared_by_location
        .get(gameplay.current_location.max(0) as usize)
        .and_then(|sections| sections.get(gameplay.current_section))
        .copied()
        .unwrap_or(false);
    if !cleared && gameplay.enemies.visible_undefeated != 0 {
        return false;
    }
    let mut lock = false;
    for (index, inside) in gameplay.connections.inside_aim.iter().enumerate() {
        if *inside {
            lock = !gameplay
                .connections
                .needs_no_item
                .get(index)
                .copied()
                .unwrap_or(true);
        }
    }
    lock
}

/// `World.targetLockIconVisible`: hidden only during an active death fall.
pub fn target_lock_icon_visible(gameplay: &GameplayState) -> bool {
    gameplay.enemies.dying < 0
}

/// `World.isActiveEnemyOnRight()`.
pub fn is_active_enemy_on_right(gameplay: &GameplayState) -> bool {
    let active = gameplay.enemies.active;
    active >= 0
        && gameplay
            .enemies
            .yaw_degrees
            .get(active as usize)
            .copied()
            .unwrap_or(0.0)
            - gameplay.aim.yaw_degrees
            >= 0.0
}

// ---------------------------------------------------------------------------
// Presentation-only latches (`Hud`/`GameState` statics the engine does not
// simulate), reconstructed from public events and snapshots.
// ---------------------------------------------------------------------------

/// Dialogue-screen presentation state (`Hud`'s dialogue statics plus the
/// selection that lives in `GameState.selectedDialogueChoice`).
#[derive(Debug, Clone, Default)]
pub struct DialogueChromeState {
    /// Selected option (`GameState.selectedDialogueChoice`), reset on node
    /// entry; moved by the host's up/down input.
    pub selected: usize,
    node_key: String,
    title_scroll_started_at: i64,
    title_scroll_offset: i32,
    title_last_step_at: i32,
    title_draw_y: i32,
    options_scroll_offset: i32,
    overflow_latched: bool,
    previous_selected: usize,
    radio_scroll_started_at: i64,
    radio_scroll_applied_ticks: i32,
    easter_speaker: Option<i16>,
    easter_line: usize,
}

impl DialogueChromeState {
    fn reset(&mut self, node_key: String, wall_now: i64) {
        *self = Self {
            node_key,
            title_scroll_started_at: wall_now,
            radio_scroll_started_at: wall_now,
            ..Self::default()
        };
    }

    /// Keeps the cursor on an actionable row while unavailable dialogue
    /// branches remain visible as disabled context.
    pub(crate) fn normalize_choice(&mut self, choices: &[stalker_engine::VisibleChoice]) {
        if choices
            .get(self.selected)
            .is_some_and(|choice| choice.available)
        {
            return;
        }
        if let Some(index) = choices.iter().position(|choice| choice.available) {
            self.selected = index;
        }
    }

    pub(crate) fn move_choice(&mut self, choices: &[stalker_engine::VisibleChoice], direction: i8) {
        self.normalize_choice(choices);
        let destination = if direction < 0 {
            (0..self.selected)
                .rev()
                .find(|&index| choices[index].available)
        } else {
            (self.selected + 1..choices.len()).find(|&index| choices[index].available)
        };
        if let Some(index) = destination {
            self.selected = index;
        }
    }

    pub(crate) fn selected_choice(
        &mut self,
        choices: &[stalker_engine::VisibleChoice],
    ) -> Option<usize> {
        self.normalize_choice(choices);
        choices
            .get(self.selected)
            .is_some_and(|choice| choice.available)
            .then_some(self.selected)
    }

    fn begin_easter_monologue(&mut self, speaker: i16, wall_now: i64) {
        if self.easter_speaker != Some(speaker) {
            self.easter_speaker = Some(speaker);
            self.easter_line = 0;
            self.reset_title_scroll(wall_now);
        }
    }

    fn reset_title_scroll(&mut self, wall_now: i64) {
        self.title_scroll_started_at = wall_now;
        self.title_scroll_offset = 0;
        self.title_last_step_at = 0;
        self.title_draw_y = 0;
    }

    /// Advances an easter monologue. `true` means the final line was already
    /// showing and the mounted recovered dialogue should now be dismissed.
    pub(crate) fn advance_easter_monologue(
        &mut self,
        speaker: i16,
        line_count: usize,
        wall_now: i64,
    ) -> bool {
        self.begin_easter_monologue(speaker, wall_now);
        if self.easter_line + 1 >= line_count {
            true
        } else {
            self.easter_line += 1;
            self.reset_title_scroll(wall_now);
            false
        }
    }

    /// The original radio crawl waits 50 paints, then moves on every paint.
    /// It has no wall-clock rate, so it ran at the device's achieved gameplay
    /// frame rate. Modern hosts derive those ticks from a conservative 10 Hz
    /// N70 presentation cadence: a five-second reading hold followed by the
    /// same recovered per-paint pixel step, independent of a 60--144 Hz host.
    fn advance_radio_scroll(
        &mut self,
        wall_now: i64,
        pixels_per_tick: i32,
        reset_after_pixels: i32,
    ) {
        const REFERENCE_FPS: i64 = 10;
        const HOLD_TICKS: i32 = 50;
        let elapsed = wall_now.saturating_sub(self.radio_scroll_started_at);
        let ticks = ((elapsed.saturating_mul(REFERENCE_FPS)) / 1_000) as i32;
        if ticks < HOLD_TICKS || ticks <= self.radio_scroll_applied_ticks {
            return;
        }
        let first = self.radio_scroll_applied_ticks.max(HOLD_TICKS - 1);
        self.options_scroll_offset += (ticks - first) * pixels_per_tick;
        self.radio_scroll_applied_ticks = ticks;
        if self.options_scroll_offset >= reset_after_pixels {
            self.options_scroll_offset = 0;
            self.radio_scroll_started_at = wall_now;
            self.radio_scroll_applied_ticks = 0;
        }
    }
}

/// The `Hud` statics the engine treats as presentation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HudNotification {
    Money(i32),
    Item(stalker_engine::items::ItemId),
    PlayerLevel(i32),
}

#[derive(Debug, Clone)]
pub struct HudState {
    pub damage_overlay_active: bool,
    pub damage_overlay_until: i32,
    recoil_active: bool,
    recoil_started_at: i32,
    muzzle_flash_pending: bool,
    /// Money, pickup, and level announcements share one side slot and FIFO.
    /// One kill can grant several items and cross a level threshold in the
    /// same frame, and none may overwrite another.
    notification: Option<HudNotification>,
    notification_queue: VecDeque<HudNotification>,
    notification_frame: i8,
    /// A short empty beat makes two consecutive copies of the same item read
    /// as two announcements instead of one sprite held for twice as long.
    notification_gap_frames: i32,
    /// `PlatformUtil.framesPerSecond`, measured by `recordFrame()`'s
    /// recovered arithmetic on the wall clock (boot value 30).
    frames_per_second: i32,
    frames_since_sample: i32,
    fps_sample_start_wall: i64,
    pub dialogue: DialogueChromeState,
}

impl Default for HudState {
    fn default() -> Self {
        Self {
            damage_overlay_active: false,
            damage_overlay_until: 0,
            recoil_active: false,
            recoil_started_at: 0,
            muzzle_flash_pending: false,
            notification: None,
            notification_queue: VecDeque::new(),
            notification_frame: 0,
            notification_gap_frames: 0,
            frames_per_second: 30,
            frames_since_sample: 0,
            fps_sample_start_wall: 0,
            dialogue: DialogueChromeState::default(),
        }
    }
}

impl HudState {
    fn enqueue_notification(&mut self, notification: HudNotification) {
        if self.notification.is_none()
            && self.notification_queue.is_empty()
            && self.notification_gap_frames == 0
        {
            self.notification = Some(notification);
            self.notification_frame = 0;
        } else {
            self.notification_queue.push_back(notification);
        }
    }

    fn tick_queued_notification(&mut self) -> Option<HudNotification> {
        if self.notification.is_none() {
            if self.notification_gap_frames > 0 {
                self.notification_gap_frames -= 1;
                return None;
            }
            self.notification = self.notification_queue.pop_front();
            self.notification_frame = 0;
        }
        let current = self.notification?;
        self.notification_frame = self.notification_frame.wrapping_add(1);
        if i32::from(self.notification_frame) <= self.frames_per_second {
            return Some(current);
        }
        self.notification_frame = 0;
        self.notification = None;
        if !self.notification_queue.is_empty() {
            self.notification_gap_frames = (self.frames_per_second / 5).max(1);
        }
        None
    }

    /// `PlatformUtil.recordFrame()`'s recovered arithmetic: count paints
    /// within the sample window; past 1000 ms publish
    /// `max(1, frames * elapsed / 1000)` — the elapsed scaling included —
    /// and restart the sample.
    /// The measured paint rate, for the engine rules that branch on it
    /// (`updateWeaponRecoilCamera`). Presentation measures; the engine
    /// decides.
    pub fn frames_per_second(&self) -> i32 {
        self.frames_per_second
    }

    fn record_frame(&mut self, wall_now: i64) {
        let elapsed = wall_now - self.fps_sample_start_wall;
        if elapsed <= 1_000 {
            self.frames_since_sample += 1;
            return;
        }
        self.frames_per_second =
            1.max(((i64::from(self.frames_since_sample) * elapsed) / 1_000) as i32);
        self.frames_since_sample = 0;
        self.fps_sample_start_wall = wall_now;
    }

    /// Folds one frame's engine events and snapshot into the recovered
    /// presentation latches. Call once per advanced frame, before rendering.
    pub fn observe(&mut self, events: &[GameEvent], snapshot: &GameSnapshot, wall_now: i64) {
        // `PlatformUtil.recordFrame()`: the recovered sample is per presented
        // frame. It lives here rather than in `render_hud` because a host may
        // cache the chrome overlay and repaint it only when it changes —
        // counting those repaints measured about one frame per second, which
        // silently disabled every rule that branches on the rate (the weapon
        // recoil below ten frames, the money notification's lifetime).
        self.record_frame(wall_now);
        let Some(gameplay) = snapshot.gameplay.as_ref() else {
            return;
        };
        let sim = gameplay.simulation_time_millis as i32;
        for event in events {
            match event {
                // `fireWeapon`: muzzleFlashPending + weaponRecoil* in one
                // write.
                GameEvent::Fired => {
                    self.muzzle_flash_pending = true;
                    self.recoil_active = true;
                    self.recoil_started_at = sim;
                }
                // `applyDamage`: the 500 ms overlay window on the frozen-able
                // simulation clock.
                GameEvent::PlayerDamaged { .. } => {
                    self.damage_overlay_active = true;
                    self.damage_overlay_until = sim + 500;
                }
                // `startMoneyNotification()`: the engine reports the exact
                // recovered call, amount included. Shipped presentation puts
                // it through the same FIFO as every other gain.
                GameEvent::MoneyNotification { amount } => {
                    self.enqueue_notification(HudNotification::Money(*amount));
                }
                // The shipped announcements, on the recovered one's terms: the
                // same lifetime, the same corner of the screen.
                GameEvent::ItemNotification { item } => {
                    self.enqueue_notification(HudNotification::Item(*item));
                }
                GameEvent::LevelNotification { level } => {
                    self.enqueue_notification(HudNotification::PlayerLevel(*level));
                }
                _ => {}
            }
        }
        // `updateWeaponRecoilCamera`'s 200 ms release.
        if self.recoil_active && sim - self.recoil_started_at > 200 {
            self.recoil_active = false;
        }
        // Dialogue node changes reset the selection and both scroll clocks
        // (`initializeDialogueTextCache` + `resetDialogueTitleScroll`).
        match snapshot.active_dialogue.as_ref() {
            Some(view) => {
                let node_key = format!("{}#{}", view.phase, view.node.as_str());
                if self.dialogue.node_key != node_key {
                    self.dialogue.reset(node_key, wall_now);
                }
                self.dialogue.normalize_choice(&view.choices);
            }
            None => {
                if !self.dialogue.node_key.is_empty() {
                    self.dialogue = DialogueChromeState::default();
                }
            }
        }
    }
}

/// Everything one chrome frame reads.
pub struct ChromeFrame<'a> {
    pub snapshot: &'a GameSnapshot,
    /// The loaded level map, for the usable-connection reticle rule.
    pub level_map: Option<&'a LevelMap>,
    /// Wall-clock milliseconds (`System.currentTimeMillis` flows).
    pub wall_now: i64,
    /// The shared audio director's hidden-code latch. It is carried into the
    /// frame rather than copied into presentation state.
    pub letov_easter_egg: bool,
}

/// `Hud.render()`: the per-mode dispatch. Draws one frame of recovered chrome
/// onto `surface` (call [`Surface::begin_frame`] first).
pub fn render_hud(
    surface: &mut Surface,
    pack: &ChromePack,
    frame: &ChromeFrame<'_>,
    state: &mut HudState,
) {
    let Some(gameplay) = frame.snapshot.gameplay.as_ref() else {
        return;
    };

    match gameplay.mode {
        PlayMode::LoadLocation | PlayMode::FinalizeSublevelConnection | PlayMode::LoadRequested => {
            draw_loading_screen(surface, pack);
        }
        // `Hud.render`'s OPENING_NARRATIVE arm draws the narrative screen;
        // its scroll clock lives in the chrome flow
        // (`screens::OpeningNarrative`), which paints over this frame.
        PlayMode::OpeningNarrative => {}
        _ if frame.snapshot.flags.contains("ending-cutscene-active") => {}
        PlayMode::Ending => draw_to_be_continued(surface, pack),
        PlayMode::Death => draw_death_screen(surface, pack),
        PlayMode::WorldMap => draw_world_map(surface, pack, frame, gameplay),
        PlayMode::Dialogue => draw_dialogue_screen(surface, pack, frame, gameplay, state),
        PlayMode::Playing | PlayMode::SublevelConnection => {
            // `if (!World.thirdPersonTransitionActive)`: a third-person walk
            // hides the whole weapon/reticle layer; the bottom HUD, health,
            // radiation bar, and money notification still draw.
            if !gameplay.third_person_transition_active {
                if gameplay.player.zoom_active {
                    draw_aim_reticle(surface, pack, gameplay, 2, frame.letov_easter_egg);
                } else {
                    if !gameplay.player_weapon_disabled {
                        draw_weapon_and_muzzle_flash(surface, pack, gameplay, state);
                    }
                    let trigger = nearby_dialogue_trigger(gameplay);
                    let connection = frame.level_map.is_some_and(|map| {
                        nearby_usable_connection_index(
                            gameplay,
                            map,
                            &frame.snapshot.quest_items,
                            &frame.snapshot.flags,
                        )
                        .is_some()
                    });
                    if trigger.is_some() || connection {
                        draw_aim_reticle(surface, pack, gameplay, 0, frame.letov_easter_egg);
                    } else if interaction_lock_visible(gameplay) {
                        draw_interaction_lock(surface, pack, gameplay);
                    } else {
                        draw_aim_reticle(surface, pack, gameplay, 1, frame.letov_easter_egg);
                    }
                }
            }
            draw_bottom_hud(surface, pack, frame, gameplay);
            draw_health_and_damage_overlay(surface, pack, gameplay, state);
            if gameplay.player.anti_radiation_active {
                draw_radiation_bar(surface, pack, gameplay);
            }
            draw_queued_notification(surface, pack, state);
            if frame.snapshot.paused {
                draw_paused_title(surface, pack);
            }
        }
    }
}

/// Accepted port addition: the recovered build froze the world on the pause
/// key and drew nothing, which is indistinguishable from a hung game. The
/// title uses the recovered highlight face (font 0, the archive's amber
/// `0xEE9D31` cells) rather than an invented colour, and the language tree
/// words it. Content with no language tree keeps the recovered silence.
fn draw_paused_title(surface: &mut Surface, pack: &ChromePack) {
    let Some(language) = pack.language() else {
        return;
    };
    let Ok(glyphs) = pack.encode(&language.hud.paused) else {
        return;
    };
    let font = pack.font(0);
    surface.reset_clip();
    draw_glyph_run(
        surface,
        font,
        &glyphs,
        WIDTH / 2,
        (HEIGHT - font.height()) / 2,
        1,
    );
}

/// `drawWeaponAndMuzzleFlash(byte)`.
fn draw_weapon_and_muzzle_flash(
    surface: &mut Surface,
    pack: &ChromePack,
    gameplay: &GameplayState,
    state: &mut HudState,
) {
    let base = (HEIGHT - composite_height(pack, composite_id::WEAPON_READOUT)) + 10;
    draw_weapon_layer(
        surface,
        &pack.weapons,
        &pack.muzzle_flash,
        base,
        WeaponExhibitFrame {
            current_slot: gameplay.player.current_weapon_slot,
            previous_slot: gameplay.player.previous_weapon_slot,
            simulation_time_ms: gameplay.simulation_time_millis as i32,
            reload_started_at_ms: gameplay
                .player
                .reload_animation_active
                .then_some(gameplay.player.reload_started_at_millis),
            switch_started_at_ms: gameplay
                .player
                .switch_animation_active
                .then_some(gameplay.player.switch_started_at_millis),
            muzzle_flash_visible: state.recoil_active || state.muzzle_flash_pending,
        },
    );
    if state.recoil_active || state.muzzle_flash_pending {
        state.muzzle_flash_pending = false;
    }
}

/// One exact input frame for the recovered first-person weapon layer. The
/// museum uses this to show the packed `g2d` weapons in motion without copying
/// `Hud.drawWeaponAndMuzzleFlash`'s coordinate or timing rules into the site.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WeaponExhibitFrame {
    pub current_slot: stalker_engine::items::WeaponSlot,
    pub previous_slot: stalker_engine::items::WeaponSlot,
    pub simulation_time_ms: i32,
    pub reload_started_at_ms: Option<i32>,
    pub switch_started_at_ms: Option<i32>,
    pub muzzle_flash_visible: bool,
}

/// Draws only `Hud.drawWeaponAndMuzzleFlash` onto a faithful 176×208 surface.
/// `weapon_readout_height` comes from the selected build's own `d` pack.
pub fn render_weapon_exhibit(
    surface: &mut Surface,
    weapons: &[crate::surface::ChromeImage],
    muzzle_flash: &crate::surface::ChromeImage,
    weapon_readout_height: i32,
    frame: WeaponExhibitFrame,
) {
    let base = HEIGHT - weapon_readout_height + 10;
    draw_weapon_layer(surface, weapons, muzzle_flash, base, frame);
}

fn draw_weapon_layer(
    surface: &mut Surface,
    weapons: &[crate::surface::ChromeImage],
    muzzle_flash: &crate::surface::ChromeImage,
    base: i32,
    frame: WeaponExhibitFrame,
) {
    let slot = frame.current_slot.index();
    let Some(sprite) = weapons.get(slot) else {
        return;
    };
    let x = WIDTH - sprite.width as i32;
    let mut y = base - sprite.height as i32;
    if frame.muzzle_flash_visible {
        let (dx, dy) = match frame.current_slot {
            stalker_engine::items::weapon_slot::AK_47 => (25, 10),
            stalker_engine::items::weapon_slot::GROZA_OC_14 => (10, 25),
            stalker_engine::items::weapon_slot::ENFIELD_L85S => (10, 20),
            stalker_engine::items::weapon_slot::PISTOL => (0, 0),
        };
        surface.draw_image(
            muzzle_flash,
            (x + dx) - (muzzle_flash.width as i32 >> 1),
            (y + dy) - (muzzle_flash.height as i32 >> 1),
            0,
        );
    }
    if let Some(started_at) = frame.reload_started_at_ms {
        let elapsed = frame.simulation_time_ms - started_at;
        let duration = 1_000;
        if elapsed <= duration {
            y = if elapsed <= duration / 2 {
                y + (((base - sprite.height as i32) * elapsed) / duration)
            } else {
                base - ((sprite.height as i32 * elapsed) / duration)
            };
        }
    }
    if let Some(started_at) = frame.switch_started_at_ms {
        let elapsed = frame.simulation_time_ms - started_at;
        let duration = 1_000;
        if elapsed <= duration {
            if elapsed <= duration / 2 {
                let previous_slot = frame.previous_slot.index();
                if let Some(previous) = weapons.get(previous_slot) {
                    surface.draw_image(
                        previous,
                        WIDTH - previous.width as i32,
                        (base - previous.height as i32)
                            + ((((base - previous.height as i32) - 10) * elapsed) / duration),
                        0,
                    );
                }
                return;
            }
            y = base - ((sprite.height as i32 * elapsed) / duration);
        }
    }
    surface.draw_image(sprite, x, y, 0);
}

/// `drawAimReticleAndTargetName(byte)`.
fn draw_aim_reticle(
    surface: &mut Surface,
    pack: &ChromePack,
    gameplay: &GameplayState,
    reticle: usize,
    letov_easter_egg: bool,
) {
    let Some(sprite) = pack.reticles.get(reticle) else {
        return;
    };
    let x = (WIDTH / 2) - (sprite.width as i32 / 2);
    let y = (HEIGHT / 2) - (sprite.height as i32 / 2);
    surface.draw_image(sprite, x, y, 0);
    if reticle != 0 {
        return;
    }
    let Some(trigger) = nearby_dialogue_trigger(gameplay) else {
        return;
    };
    let code = gameplay
        .interactive_trigger_codes
        .get(gameplay.current_section)
        .and_then(|codes| codes.get(trigger))
        .copied()
        .unwrap_or(stalker_engine::items::trigger_code::NONE);
    let Some(label) = speaker_label(pack, gameplay, code.0, letov_easter_egg) else {
        return;
    };
    let font = pack.font(0);
    let width = label.width(pack);
    label.draw(
        surface,
        pack,
        ((WIDTH / 2) - (width / 2)) + 5,
        y - font.height(),
    );
}

/// `drawInteractionLock()`.
fn draw_interaction_lock(surface: &mut Surface, pack: &ChromePack, gameplay: &GameplayState) {
    if target_lock_icon_visible(gameplay) {
        surface.draw_image(
            &pack.lock,
            (WIDTH / 2) - (pack.lock.width as i32 / 2),
            (HEIGHT / 2) - (pack.lock.height as i32 / 2),
            0,
        );
    }
}

/// `drawSoftKeys(int, int, int, boolean)`.
pub fn draw_soft_keys(
    surface: &mut Surface,
    pack: &ChromePack,
    gameplay: &GameplayState,
    left: i32,
    right: i32,
    center_text: i32,
    draw_center: bool,
) {
    let bar_width = composite_width(pack, composite_id::SOFT_KEY_BAR);
    let bar_height = composite_height(pack, composite_id::SOFT_KEY_BAR);
    let in_connection = gameplay.mode == PlayMode::SublevelConnection;
    if left == 1 {
        if center_text != -1 {
            let glyphs = text_glyphs_signed(&pack.data.text, center_text.max(0) as usize);
            draw_left_soft_key_label(
                surface,
                pack,
                gameplay,
                &glyphs,
                draw_center,
                !in_connection,
            );
        } else if !draw_center {
            draw_composite(surface, pack, composite_id::SOFT_KEY_BAR, 0, 0);
        }
        return;
    }
    if right == 1 {
        let (x, y) = if draw_center {
            (WIDTH - ((3 * bar_width) / 4), (HEIGHT - bar_height) + 1)
        } else {
            draw_composite(surface, pack, composite_id::WEAPON_READOUT, 0, 0);
            (WIDTH - ((3 * bar_width) / 4), (HEIGHT - bar_height) + 2)
        };
        if center_text != -1 {
            let rifle_equipped = gameplay.player.equipped_item_instance_ids_by_slot[0].is_some();
            let font = if (center_text != text_id::WEAPON_TOGGLE as i32 || rifle_equipped)
                && !in_connection
            {
                0
            } else {
                1
            };
            draw_text(
                surface,
                &pack.data.text,
                pack.font(font),
                center_text.max(0) as usize,
                x,
                y,
                0,
            );
        }
    }
}

/// Draws runtime-authored text in the left soft-key slot. `enabled = false`
/// uses the recovered regular/gray face, matching every other unavailable
/// soft action.
pub fn draw_left_soft_key_label(
    surface: &mut Surface,
    pack: &ChromePack,
    gameplay: &GameplayState,
    glyphs: &[i8],
    draw_center: bool,
    enabled: bool,
) {
    let bar_width = composite_width(pack, composite_id::SOFT_KEY_BAR);
    let bar_height = composite_height(pack, composite_id::SOFT_KEY_BAR);
    let (x, y) = if draw_center {
        (bar_width / 4, (HEIGHT - bar_height) + 1)
    } else {
        draw_composite(surface, pack, composite_id::SOFT_KEY_BAR, 0, 0);
        (bar_width / 4, (HEIGHT - bar_height) + 2)
    };
    let enabled = enabled && gameplay.mode != PlayMode::SublevelConnection;
    draw_glyph_run(surface, pack.font(usize::from(!enabled)), glyphs, x, y, 0);
}

/// `drawBottomHud()`.
fn draw_bottom_hud(
    surface: &mut Surface,
    pack: &ChromePack,
    frame: &ChromeFrame<'_>,
    gameplay: &GameplayState,
) {
    let bar_height = composite_height(pack, composite_id::SOFT_KEY_BAR);
    surface.set_color(0);
    surface.fill_rect(0, HEIGHT - (bar_height >> 1), WIDTH, bar_height >> 1);
    surface.draw_image(&pack.hud_frame, 0, 0, 0);
    let readout_x = ((WIDTH / 2) - 36) + 7;
    let bottom_y = HEIGHT - composite_height(pack, composite_id::BOTTOM_HUD);
    draw_soft_keys(surface, pack, gameplay, 1, 0, 1, true);
    // The original calls the left arm twice before the right arm; preserved.
    draw_soft_keys(surface, pack, gameplay, 1, 0, 1, true);
    // `autumn_camp` is a terminal unarmed scene. Keep the menu affordance,
    // health frame, and damage feedback, but do not advertise a weapon key or
    // render ammunition for a pistol which the scene removed from inventory.
    if gameplay.player_weapon_disabled {
        return;
    }
    let right_label = if frame.snapshot.flags.contains("radio-available") {
        text_id::RADIO_SOFT as i32
    } else if frame.snapshot.flags.contains("map-available") {
        text_id::MAP as i32
    } else {
        text_id::WEAPON_TOGGLE as i32
    };
    draw_soft_keys(surface, pack, gameplay, 0, 1, right_label, true);
    let font1 = pack.font(1);
    let separator_width =
        measure_text_with_cell_spacing(&pack.data.text, font1, text_id::AMMO_SEPARATOR);
    let ammo = gameplay
        .player
        .weapon_ammo_by_slot
        .get(gameplay.player.current_weapon_slot.index())
        .copied()
        .unwrap_or(0);
    let ammo_x = (readout_x + 24)
        - if ammo / 10 > 0 {
            separator_width * 2
        } else {
            separator_width + 1
        };
    let text_y =
        (bottom_y + (composite_height(pack, composite_id::BOTTOM_HUD) / 2)) - (font1.height() / 2);
    draw_unsigned_integer(surface, font1, ammo, ammo_x, text_y, 0);
    draw_text(
        surface,
        &pack.data.text,
        font1,
        text_id::AMMO_SEPARATOR,
        readout_x + 24,
        text_y,
        0,
    );
    // The second number is what a reload can actually deliver: the carried
    // spare magazine's recovered capacity, or 0 on the weapon's last
    // magazine — an accepted port aid over the recovered static capacity.
    // The capacities come from the engine's own magazine rule rather than a
    // second table here. The pistol never reloads and keeps its recovered 12.
    let magazine = match gameplay.player.current_weapon_slot {
        stalker_engine::items::weapon_slot::PISTOL => 12,
        slot => frame
            .snapshot
            .inventory
            .iter()
            .filter_map(|item| stalker_engine::items::magazine_rule(item.item_type))
            .find(|(magazine_slot, _, _)| *magazine_slot == slot.index())
            .map(|(_, _, rounds)| rounds)
            .unwrap_or(0),
    };
    draw_unsigned_integer(
        surface,
        font1,
        magazine,
        readout_x + 24 + separator_width,
        text_y,
        0,
    );
}

/// `drawHealthAndDamageOverlay(boolean)` with `showDamageFlash == false`.
fn draw_health_and_damage_overlay(
    surface: &mut Surface,
    pack: &ChromePack,
    gameplay: &GameplayState,
    state: &mut HudState,
) {
    surface.set_clip(0, 0, WIDTH, HEIGHT);
    if state.damage_overlay_active {
        if gameplay.simulation_time_millis as i32 >= state.damage_overlay_until {
            state.damage_overlay_active = false;
        }
        let overlay = &pack.damage_overlay;
        let y = (HEIGHT / 2) - (overlay.height as i32 / 2);
        if gameplay.radiation_damage_active {
            surface.draw_image(overlay, 0, y, 0);
            surface.draw_region(
                overlay,
                0,
                0,
                overlay.width as i32,
                overlay.height as i32,
                2,
                WIDTH - overlay.width as i32,
                y,
                0,
            );
        } else if is_active_enemy_on_right(gameplay) {
            surface.draw_image(overlay, 0, y, 0);
        } else {
            surface.draw_region(
                overlay,
                0,
                0,
                overlay.width as i32,
                overlay.height as i32,
                2,
                WIDTH - overlay.width as i32,
                y,
                0,
            );
        }
    }
    let maximum = gameplay.player.maximum_health.max(1);
    let bar_width = (55 * gameplay.player.current_health) / maximum;
    let bounds = composite_part_bounds(pack, composite_id::HEALTH_OVERLAY, 1, 0);
    let bar_x = bounds[0] + 1;
    let bar_y = (bounds[1] + (composite_height(pack, composite_id::HEALTH_OVERLAY) / 2)) - 1;
    for row in 0..3 {
        surface.set_color(if row == 1 { 15_704_963 } else { 9_251_614 });
        surface.fill_rect(bar_x, bar_y + row, bar_width, 1);
    }
}

/// `drawHealthAndDamageOverlay(boolean)` with `showDamageFlash == true` —
/// the equipment screen's call. The damage overlay (and its expiry write)
/// is skipped entirely; the three-row bar draws at the recovered
/// EQUIPMENT_BACKGROUND part-6 anchor offset by the HEALTH_OVERLAY measure.
pub fn draw_equipment_health_bar(
    surface: &mut Surface,
    pack: &ChromePack,
    gameplay: &GameplayState,
) {
    surface.set_clip(0, 0, WIDTH, HEIGHT);
    let maximum = gameplay.player.maximum_health.max(1);
    let bar_width = (55 * gameplay.player.current_health) / maximum;
    let anchor = composite_part_bounds(pack, composite_id::EQUIPMENT_BACKGROUND, 6, 0);
    let bar_x = anchor[0] + composite_width(pack, composite_id::HEALTH_OVERLAY);
    let bar_y = (anchor[1] + (composite_height(pack, composite_id::HEALTH_OVERLAY) / 2)) - 1;
    for row in 0..3 {
        surface.set_color(if row == 1 { 15_704_963 } else { 9_251_614 });
        surface.fill_rect(bar_x, bar_y + row, bar_width, 1);
    }
}

/// `drawRadiationBar()`.
fn draw_radiation_bar(surface: &mut Surface, pack: &ChromePack, gameplay: &GameplayState) {
    let icon_x = composite_part_bounds(pack, composite_id::RADIATION_BAR, 0, 0)[0];
    let part = composite_part_bounds(pack, composite_id::RADIATION_BAR, 1, 0);
    let half = composite_height(pack, composite_id::RADIATION_BAR) / 2;
    let mid_y = (part[1] + half) - 1;
    let bar_x = part[0] + 1;
    let bar_width = (55 * gameplay.player.anti_radiation_remaining_millis) / 20_000;
    surface.draw_image(&pack.radiation_icon, icon_x, mid_y - (half - 1), 0);
    for row in 0..3 {
        surface.set_color(if row == 1 { 2_670_136 } else { 1_594_115 });
        surface.fill_rect(bar_x, mid_y + row, bar_width, 1);
    }
}

/// One right-side FIFO for money, items, and character levels. It retains the
/// recovered money lifetime and money layout; the two shipped event types use
/// that same slot rather than competing overlays.
fn draw_queued_notification(surface: &mut Surface, pack: &ChromePack, state: &mut HudState) {
    let Some(notification) = state.tick_queued_notification() else {
        return;
    };
    match notification {
        HudNotification::Money(amount) => {
            // The original's `< 100` branch is dead: `< 1000` overrides it.
            let digits = if amount >= 1_000 { 4 } else { 3 };
            let x = WIDTH - (6 * digits);
            let y = HEIGHT / 2;
            let font = pack.font(0);
            draw_unsigned_integer(surface, font, amount, x, y, 0);
            draw_text(
                surface,
                &pack.data.text,
                font,
                text_id::MONEY_SYMBOL,
                WIDTH - 6,
                y,
                0,
            );
        }
        HudNotification::Item(item) => {
            let sprite = crate::inventory::item_sprite_id(item);
            if sprite.0 < 0 {
                return;
            }
            let width = crate::inventory::item_width(pack, item);
            crate::sprites::draw_composite(
                surface,
                pack,
                sprite,
                WIDTH - width.max(0) - 2,
                HEIGHT / 2,
            );
        }
        HudNotification::PlayerLevel(level) => {
            let mut glyphs = text_glyphs_signed(&pack.data.text, text_id::PLAYER_LEVEL);
            glyphs.extend(unsigned_decimal_glyphs(level));
            let font = pack.font(0);
            let right = WIDTH - 2;
            let y = HEIGHT / 2;
            draw_glyph_run(surface, font, &glyphs, right, y, 2);
            // The packed font has no stable cross-language `+` glyph slot.
            // Draw the sign as the same one-pixel HUD stroke immediately to
            // the left of the localized level label.
            let label_width = crate::text::measure_glyphs(font, &glyphs);
            let plus_x = right - label_width - 5;
            let plus_y = y + font.height() / 2;
            surface.set_color(0xEE9D31);
            surface.fill_rect(plus_x, plus_y, 3, 1);
            surface.fill_rect(plus_x + 1, plus_y - 1, 1, 3);
        }
    }
}

/// `drawLoadingScreen()`.
pub fn draw_loading_screen(surface: &mut Surface, pack: &ChromePack) {
    surface.set_color(0);
    surface.fill_rect(0, 0, WIDTH, HEIGHT);
    let font = pack.font(0);
    draw_text(
        surface,
        &pack.data.text,
        font,
        text_id::LOADING,
        (WIDTH / 2) - 20,
        (HEIGHT / 2) - (font.height() / 2),
        0,
    );
}

fn font0_glyph10_width(pack: &ChromePack) -> i32 {
    pack.font(0)
        .glyph_width
        .get(10)
        .copied()
        .map(i32::from)
        .unwrap_or(0)
}

/// `drawDeathScreen()`.
fn draw_death_screen(surface: &mut Surface, pack: &ChromePack) {
    surface.set_clip(0, 0, WIDTH, HEIGHT);
    surface.set_color(0);
    surface.fill_rect(0, 0, WIDTH, HEIGHT);
    draw_text(
        surface,
        &pack.data.text,
        pack.font(0),
        text_id::YOU_ARE_KILLED,
        (WIDTH / 2) - ((font0_glyph10_width(pack) * 9) / 2),
        HEIGHT / 2,
        0,
    );
}

/// `drawToBeContinuedScreen()`.
fn draw_to_be_continued(surface: &mut Surface, pack: &ChromePack) {
    surface.set_clip(0, 0, WIDTH, HEIGHT);
    surface.set_color(0);
    surface.fill_rect(0, 0, WIDTH, HEIGHT);
    let glyph10 = font0_glyph10_width(pack);
    let font = pack.font(0);
    draw_text(
        surface,
        &pack.data.text,
        font,
        text_id::TO_BE,
        ((WIDTH / 2) - ((glyph10 * 11) / 2)) - 5,
        (HEIGHT / 2) - font.height(),
        0,
    );
    draw_text(
        surface,
        &pack.data.text,
        font,
        text_id::CONTINUED,
        ((WIDTH / 2) - ((glyph10 * 7) / 2)) - 5,
        (HEIGHT / 2) + font.height(),
        0,
    );
}

/// `Hud.mapLocationPositions`: marker part bounds 4..=19 (location 16 shares
/// part 19 with location 15, a preserved duplicate).
pub fn map_location_position(pack: &ChromePack, location: i32) -> (i32, i32) {
    let part = (location + 4).min(19);
    let bounds = composite_part_bounds(pack, composite_id::MAP_LOCATION_MARKERS, part, 0);
    (bounds[0], bounds[1])
}

fn location_available(snapshot: &GameSnapshot, location: i32) -> bool {
    // `GameState.isMapLocationAvailable`:
    //
    //     (!locationClosed[id] && (locationRepeatable[id] || locationUnlocked[id]))
    //
    // A *repeatable* location is available whether or not it was ever
    // unlocked, and the camps are precisely the repeatable ones -
    // `commitMapTravelSelection` sets `locationRepeatable[current]` for
    // locations 1, 6 and 12 and closes every other location behind the
    // player. Reading only the unlocked set therefore dropped the camp
    // markers off the world map, which is the one class of location the
    // player can always return to.
    let name = location_name(location);
    !snapshot.closed_locations.contains(&name)
        && (snapshot.repeatable_locations.contains(&name)
            || snapshot.unlocked_locations.contains(&name))
}

/// `GameState.mapLocationTextIndex`.
fn map_location_text_index(location: i32) -> i32 {
    MAP_LOCATION_ORDER
        .iter()
        .position(|&entry| i32::from(entry) == location)
        .map(|index| index as i32)
        .unwrap_or(-1)
}

/// `drawWorldMap()` plus `drawMapTravelMarker()` and
/// `drawMapLocationLabel()`.
fn draw_world_map(
    surface: &mut Surface,
    pack: &ChromePack,
    frame: &ChromeFrame<'_>,
    gameplay: &GameplayState,
) {
    surface.set_clip(0, 0, WIDTH, HEIGHT);
    if let Some(background) = pack.image(12) {
        surface.draw_image(background, 0, 0, 0);
    }
    // drawMapTravelMarker.
    surface.set_color(65_280);
    let (selected_x, selected_y) = map_location_position(pack, gameplay.selected_location);
    if gameplay.travel.active {
        let elapsed = (frame.wall_now - gameplay.travel.started_at_millis) as i32;
        let (start_x, start_y) = gameplay
            .travel
            .start_position
            .map(|position| (position[0], position[1]))
            .unwrap_or_else(|| {
                map_location_position(pack, i32::from(gameplay.travel.start_location))
            });
        let dx = selected_x - start_x;
        let dy = selected_y - start_y;
        let duration = (1_000 * ((dx * dx + dy * dy) as f64).sqrt() as i32) / 30;
        if elapsed > duration || duration <= 0 {
            surface.draw_line(selected_x, 0, selected_x, HEIGHT);
            surface.draw_line(0, selected_y, WIDTH, selected_y);
        } else {
            draw_sprite(
                surface,
                pack,
                sprite_id::MAP_TRAVEL_MARKER,
                start_x + ((dx * elapsed) / duration),
                start_y + ((dy * elapsed) / duration),
                0,
            );
        }
    } else if let Some([x, y]) = gameplay.map_position_override {
        // A cleared encounter leaves the player between locations. Keep the
        // travel dot on the rolled route point until they confirm the next
        // leg instead of snapping it to the room which donated the scenery.
        draw_sprite(surface, pack, sprite_id::MAP_TRAVEL_MARKER, x, y, 0);
    }
    surface.draw_line(selected_x, 0, selected_x, HEIGHT);
    surface.draw_line(0, selected_y, WIDTH, selected_y);
    for location in 0..17 {
        if location_available(frame.snapshot, location)
            || location == gameplay.current_location
            || i32::from(gameplay.travel.start_location) == location
        {
            let repeatable = frame
                .snapshot
                .repeatable_locations
                .contains(&location_name(location));
            let marker = if repeatable || location == 0 {
                sprite_id::MAP_MARKER_CURRENT
            } else {
                sprite_id::MAP_MARKER_UNVISITED
            };
            let (x, y) = map_location_position(pack, location);
            draw_sprite(surface, pack, marker, x - 5, y - 5, 0);
        }
    }
    // drawMapLocationLabel. The original caches the wrapped label on
    // selection change; recomputing each frame is steady-state identical.
    let font0 = pack.font(0);
    let selected = gameplay.selected_location;
    let text_index = map_location_text_index(selected) + 354;
    let label_id = if selected == 0 {
        Some(text_id::PLACE_OF_ACCIDENT)
    } else if text_index >= 354 {
        Some(text_index as usize)
    } else if selected == 1 || selected == 6 || selected == 12 {
        Some(text_id::CAMP)
    } else {
        None
    };
    if let Some(label_id) = label_id {
        let lines = wrap_text(&pack.data.text, font0, label_id, MAP_LABEL_WIDTH);
        let y = (HEIGHT - composite_height(pack, composite_id::SOFT_KEY_BAR))
            - (font0.height() * (lines.len() as i32 + 1));
        draw_wrapped_text(
            surface,
            &pack.data.text,
            font0,
            label_id,
            5,
            y,
            0,
            &lines,
            0,
            -1,
        );
    }
    draw_composite(surface, pack, composite_id::WORLD_MAP, 0, 0);
    draw_soft_keys(
        surface,
        pack,
        gameplay,
        0,
        1,
        text_id::MAP_CONFIRM as i32,
        true,
    );
}

fn wrap_encoded_runtime_line(
    font: &crate::text::FontFace,
    text: &str,
    max_width: i32,
    encode: impl Fn(&str) -> Result<Vec<i8>, char>,
) -> Vec<Vec<i8>> {
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        let candidate = if current.is_empty() {
            word.to_owned()
        } else {
            format!("{current} {word}")
        };
        let Ok(candidate_glyphs) = encode(&candidate) else {
            continue;
        };
        if !current.is_empty()
            && measure_glyphs_with_cell_spacing(font, &candidate_glyphs) > max_width
        {
            if let Ok(glyphs) = encode(&current) {
                lines.push(glyphs);
            }
            current = word.to_owned();
        } else {
            current = candidate;
        }
    }
    if let Ok(glyphs) = encode(&current) {
        if !glyphs.is_empty() {
            lines.push(glyphs);
        }
    }
    lines
}

fn wrap_runtime_line(pack: &ChromePack, text: &str, max_width: i32) -> Vec<Vec<i8>> {
    wrap_encoded_runtime_line(pack.baseline_font(0), text, max_width, |line| {
        pack.encode_baseline(line)
    })
}

/// Greedy wrapping for a glyph run assembled from recovered and runtime text.
/// Unlike two separately wrapped blocks, this lets the first runtime-authored
/// word continue on the recovered sentence's final visual line.
fn wrap_encoded_glyphs(
    font: &crate::text::FontFace,
    glyphs: &[i8],
    max_width: i32,
) -> Vec<Vec<i8>> {
    let mut lines = Vec::new();
    for source_line in glyphs.split(|glyph| i32::from(*glyph) == NEWLINE_GLYPH) {
        let mut current = Vec::new();
        for word in source_line
            .split(|glyph| i32::from(*glyph) == SPACE_GLYPH)
            .filter(|word| !word.is_empty())
        {
            let mut candidate = current.clone();
            if !candidate.is_empty() {
                candidate.push(SPACE_GLYPH as i8);
            }
            candidate.extend_from_slice(word);
            if !current.is_empty() && measure_glyphs_with_cell_spacing(font, &candidate) > max_width
            {
                lines.push(std::mem::take(&mut current));
                current.extend_from_slice(word);
            } else {
                current = candidate;
            }
        }
        if !current.is_empty() {
            lines.push(current);
        }
    }
    lines
}

fn whistler_rescue_reply_lines(
    pack: &ChromePack,
    title_slot: usize,
    hint: &str,
    max_width: i32,
) -> Option<Vec<Vec<i8>>> {
    let mut glyphs = text_glyphs_signed(&pack.data.text, title_slot);
    while glyphs
        .last()
        .is_some_and(|glyph| matches!(i32::from(*glyph), SPACE_GLYPH | NEWLINE_GLYPH))
    {
        glyphs.pop();
    }
    let hint = pack.encode(hint).ok()?;
    if !glyphs.is_empty() && !hint.is_empty() {
        glyphs.push(SPACE_GLYPH as i8);
    }
    glyphs.extend(hint);
    Some(wrap_encoded_glyphs(pack.font(0), &glyphs, max_width))
}

/// `drawDialogueScreen()` with `drawDialogueTitle()` and
/// `drawDialogueOptions()`.
fn draw_dialogue_screen(
    surface: &mut Surface,
    pack: &ChromePack,
    frame: &ChromeFrame<'_>,
    gameplay: &GameplayState,
    state: &mut HudState,
) {
    surface.set_color(0);
    surface.fill_rect(0, 0, WIDTH, HEIGHT);
    let Some(view) = frame.snapshot.active_dialogue.as_ref() else {
        return;
    };
    draw_composite(surface, pack, composite_id::DIALOGUE_SPEAKER_AREA, 0, -3);
    let speaker_code = view
        .speech
        .last()
        .and_then(|speech| speaker_code(speech.speaker.as_str()));
    let speaker_id = speaker_code.and_then(speaker_text_id);
    let mut name_y = 5;
    if speaker_id == Some(text_id::RADIO_NAME) {
        name_y += composite_part_bounds(pack, composite_id::DIALOGUE_PANEL, 3, 0)[3]
            + composite_part_bounds(pack, composite_id::DIALOGUE_PANEL, 4, 0)[3]
            + composite_part_bounds(pack, composite_id::DIALOGUE_PANEL, 5, 0)[3];
    }
    if let Some(label) =
        speaker_code.and_then(|code| speaker_label(pack, gameplay, code, frame.letov_easter_egg))
    {
        label.draw(surface, pack, 15, name_y);
    }
    draw_soft_keys(surface, pack, gameplay, 0, 1, text_id::SKIP as i32, true);

    let is_radio = speaker_id == Some(text_id::RADIO_NAME);
    let font0 = pack.font(0);
    let monologue = letov_monologue(gameplay, view, frame.letov_easter_egg);

    // drawDialogueTitle: the current node's speech line, wrapped at 150 and
    // auto-scrolled after four seconds when it overflows the 66-pixel band.
    let title_key = view.speech.last().map(|speech| speech.text.as_str());
    let title_slot = title_key.and_then(key_slot);
    // The one runtime-authored speech line: the retired Whistler's camp
    // dismissal, worded by the language tree rather than a recovered slot.
    let camp_dismissal = title_key == Some(stalker_content::WHISTLER_CAMP_DISMISSAL_KEY);
    if title_slot.is_some() || camp_dismissal {
        let runtime_lines = monologue.map(|(speaker, lines)| {
            state
                .dialogue
                .begin_easter_monologue(speaker, frame.wall_now);
            wrap_runtime_line(
                pack,
                lines[state.dialogue.easter_line.min(lines.len() - 1)],
                150,
            )
        });
        let supplemented_lines = if runtime_lines.is_some() {
            None
        } else if camp_dismissal {
            pack.language().map(|language| {
                wrap_runtime_line(pack, &language.dialogue.whistler_camp_dismissal, 150)
            })
        } else if speaker_code == Some(16) && title_slot == Some(162) {
            pack.language().and_then(|language| {
                whistler_rescue_reply_lines(pack, 162, &language.dialogue.whistler_key_hint, 150)
            })
        } else {
            None
        };
        let ledger_lines = (runtime_lines.is_none() && supplemented_lines.is_none())
            .then(|| title_slot.map(|slot| wrap_text(&pack.data.text, font0, slot, 150)))
            .flatten();
        let line_count = runtime_lines.as_ref().map_or_else(
            || {
                supplemented_lines
                    .as_ref()
                    .map_or_else(|| ledger_lines.as_ref().map_or(0, Vec::len), Vec::len)
            },
            Vec::len,
        );
        let line_height = font0.height();
        let band_lines = 66 / line_height.max(1);
        let total_height = line_height * line_count as i32;
        let dialogue = &mut state.dialogue;
        if line_count as i32 > band_lines {
            let elapsed = (frame.wall_now - dialogue.title_scroll_started_at) as i32;
            if elapsed >= 4_000 && elapsed - dialogue.title_last_step_at >= 200 {
                dialogue.title_last_step_at = elapsed;
                dialogue.title_scroll_offset += line_height / 4;
                dialogue.title_draw_y = (12 + line_height) - dialogue.title_scroll_offset;
                if dialogue.title_scroll_offset > total_height {
                    dialogue.title_draw_y = 12 + line_height;
                    dialogue.title_scroll_started_at = frame.wall_now;
                    dialogue.title_scroll_offset = 0;
                    dialogue.title_last_step_at = 0;
                }
            } else if dialogue.title_draw_y == 0 {
                dialogue.title_draw_y = 12 + line_height;
            }
        } else {
            dialogue.title_draw_y = 12 + line_height;
        }
        surface.set_clip(10, 12 + line_height, 150, 65);
        if let Some(lines) = runtime_lines {
            for (index, glyphs) in lines.iter().enumerate() {
                draw_glyph_run(
                    surface,
                    pack.baseline_font(0),
                    glyphs,
                    10,
                    state.dialogue.title_draw_y + index as i32 * line_height,
                    0,
                );
            }
        } else if let Some(lines) = supplemented_lines {
            for (index, glyphs) in lines.iter().enumerate() {
                draw_glyph_run(
                    surface,
                    font0,
                    glyphs,
                    10,
                    state.dialogue.title_draw_y + index as i32 * line_height,
                    0,
                );
            }
        } else if let (Some(slot), Some(lines)) = (title_slot, ledger_lines) {
            draw_wrapped_text(
                surface,
                &pack.data.text,
                font0,
                slot,
                10,
                state.dialogue.title_draw_y,
                0,
                &lines,
                0,
                -1,
            );
        }
    }

    if monologue.is_some() {
        return;
    }

    // drawDialogueOptions.
    surface.set_clip(10, DIALOGUE_OPTIONS_TOP_Y, 150, 65);
    if view.finished || view.choices.is_empty() {
        return;
    }
    let dialogue = &mut state.dialogue;
    dialogue.normalize_choice(&view.choices);
    if dialogue.selected != dialogue.previous_selected {
        dialogue.overflow_latched = false;
    }
    dialogue.previous_selected = dialogue.selected;
    let mut pen_y = DIALOGUE_OPTIONS_TOP_Y;
    for (index, choice) in view.choices.iter().enumerate() {
        let Some(slot) = key_slot(choice.text.as_str()) else {
            continue;
        };
        let selected = (choice.available && index == dialogue.selected) || is_radio;
        let mut font_index = if selected { 0 } else { 1 };
        let font = pack.font(font_index);
        let lines = wrap_text(&pack.data.text, font, slot, 150);
        let line_height = font.height();
        let block_height = lines.len() as i32 * line_height;
        let overflows = pen_y + block_height >= DIALOGUE_OPTIONS_BOTTOM_Y;
        if pen_y - dialogue.options_scroll_offset < DIALOGUE_OPTIONS_TOP_Y
            && index == dialogue.selected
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
        if !choice.available {
            font_index = 1;
        }
        if is_radio && overflows {
            dialogue.advance_radio_scroll(
                frame.wall_now,
                line_height >> 3,
                (pen_y + block_height) - (DIALOGUE_OPTIONS_TOP_Y + 33),
            );
        }
        let draw_font = pack.font(font_index);
        let draw_lines = wrap_text(&pack.data.text, draw_font, slot, 150);
        draw_wrapped_text(
            surface,
            &pack.data.text,
            draw_font,
            slot,
            10,
            pen_y - dialogue.options_scroll_offset,
            0,
            &draw_lines,
            0,
            -1,
        );
        if !choice.available {
            surface.dim_rect(
                10,
                pen_y - dialogue.options_scroll_offset,
                150,
                draw_lines.len() as i32 * draw_font.height(),
            );
        }
        if overflows && index == dialogue.selected && !dialogue.overflow_latched && !is_radio {
            dialogue.options_scroll_offset = (pen_y + block_height) - DIALOGUE_OPTIONS_BOTTOM_Y;
            dialogue.overflow_latched = true;
            return;
        }
        pen_y += block_height + (line_height / 2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letov_aliases_cover_the_four_first_camp_speakers() {
        assert_eq!(letov_camp_alias(1, 7, true), Some("Рябинов"));
        assert_eq!(letov_camp_alias(1, 5, true), Some("Махно"));
        assert_eq!(letov_camp_alias(1, 4, true), Some("Селиванов"));
        assert_eq!(letov_camp_alias(1, 6, true), Some("Летов"));
        assert_eq!(letov_camp_alias(0, 7, true), None, "only the first camp");
        assert_eq!(letov_camp_alias(1, 7, false), None, "only after letov");
    }

    #[test]
    fn easter_monologues_advance_one_line_then_dismiss() {
        let mut state = DialogueChromeState::default();
        for line in 1..MAKHNO_LINES.len() {
            assert!(!state.advance_easter_monologue(5, MAKHNO_LINES.len(), line as i64));
            assert_eq!(state.easter_line, line);
        }
        assert!(state.advance_easter_monologue(5, MAKHNO_LINES.len(), 10));

        state.begin_easter_monologue(7, 11);
        assert_eq!(state.easter_line, 0, "a different speaker starts over");
        for line in 1..RYABINOV_LINES.len() {
            assert!(!state.advance_easter_monologue(7, RYABINOV_LINES.len(), 11 + line as i64));
        }
        assert!(state.advance_easter_monologue(7, RYABINOV_LINES.len(), 30));

        state.begin_easter_monologue(4, 31);
        assert_eq!(state.easter_line, 0, "Selivanov starts on his first line");
        for line in 1..SELIVANOV_LINES.len() {
            assert!(!state.advance_easter_monologue(4, SELIVANOV_LINES.len(), 31 + line as i64));
        }
        assert!(state.advance_easter_monologue(4, SELIVANOV_LINES.len(), 50));

        state.begin_easter_monologue(6, 51);
        assert_eq!(state.easter_line, 0, "Letov starts on his first line");
        for line in 1..LETOV_LINES.len() {
            assert!(!state.advance_easter_monologue(6, LETOV_LINES.len(), 51 + line as i64));
        }
        assert!(state.advance_easter_monologue(6, LETOV_LINES.len(), 60));
    }

    #[test]
    fn dialogue_selection_skips_every_disabled_row() {
        let choice = |name: &str, available| stalker_engine::VisibleChoice {
            text: stalker_content::TextKey::new(name).expect("choice text key"),
            target: stalker_content::EntityId::new(format!("{name}-target"))
                .expect("choice target"),
            available,
        };
        let choices = [
            choice("disabled-first", false),
            choice("enabled-first", true),
            choice("disabled-middle", false),
            choice("enabled-last", true),
        ];
        let mut state = DialogueChromeState::default();

        state.normalize_choice(&choices);
        assert_eq!(state.selected, 1, "entry lands on the first enabled row");
        state.move_choice(&choices, 1);
        assert_eq!(state.selected, 3, "down skips a disabled middle row");
        state.move_choice(&choices, 1);
        assert_eq!(state.selected, 3, "down clamps at the final enabled row");
        state.move_choice(&choices, -1);
        assert_eq!(state.selected, 1, "up skips the disabled middle row");
        assert_eq!(state.selected_choice(&choices), Some(1));

        let unavailable = [choice("disabled-a", false), choice("disabled-b", false)];
        state.selected = 0;
        assert_eq!(
            state.selected_choice(&unavailable),
            None,
            "confirm emits no choice when no row is actionable"
        );
    }

    #[test]
    fn radio_scroll_ticks_follow_the_reference_clock_not_paint_frequency() {
        let mut sparse = DialogueChromeState::default();
        let mut busy = DialogueChromeState::default();
        sparse.reset("radio".into(), 1_000);
        busy.reset("radio".into(), 1_000);

        for now in 1_000..=5_999 {
            busy.advance_radio_scroll(now, 1, 100);
        }
        sparse.advance_radio_scroll(5_999, 1, 100);
        assert_eq!(busy.options_scroll_offset, 0);
        assert_eq!(sparse.options_scroll_offset, 0);

        for now in 6_000..=6_100 {
            busy.advance_radio_scroll(now, 1, 100);
        }
        sparse.advance_radio_scroll(6_100, 1, 100);
        assert_eq!(busy.options_scroll_offset, 2);
        assert_eq!(sparse.options_scroll_offset, 2);
    }

    /// Every gain now uses the recovered money lifetime. The byte counter
    /// still wraps at 127, preserving the original high-FPS edge case.
    #[test]
    fn the_gain_fifo_uses_the_recovered_money_clock() {
        let mut state = HudState {
            frames_per_second: 30,
            ..HudState::default()
        };
        state.enqueue_notification(HudNotification::Money(250));
        for _ in 0..30 {
            assert_eq!(
                state.tick_queued_notification(),
                Some(HudNotification::Money(250))
            );
        }
        assert_eq!(state.tick_queued_notification(), None);
        assert_eq!(state.notification, None);
        assert_eq!(state.notification_frame, 0);

        let mut fast = HudState {
            frames_per_second: 200,
            ..HudState::default()
        };
        fast.enqueue_notification(HudNotification::Money(250));
        for _ in 0..1_000 {
            fast.tick_queued_notification();
        }
        assert_eq!(
            fast.notification,
            Some(HudNotification::Money(250)),
            "the byte counter wraps below 200, so the expiry never fires"
        );
    }

    #[test]
    fn money_items_and_levels_wait_for_each_other_with_a_visible_gap() {
        let mut state = HudState {
            frames_per_second: 1,
            ..HudState::default()
        };
        state.enqueue_notification(HudNotification::Money(100));
        state.enqueue_notification(HudNotification::Item(stalker_engine::items::ItemId(102)));
        state.enqueue_notification(HudNotification::Item(stalker_engine::items::ItemId(102)));
        state.enqueue_notification(HudNotification::PlayerLevel(2));

        assert_eq!(
            state.tick_queued_notification(),
            Some(HudNotification::Money(100))
        );
        assert_eq!(state.tick_queued_notification(), None);
        assert_eq!(state.tick_queued_notification(), None, "the visible gap");
        assert_eq!(
            state.tick_queued_notification(),
            Some(HudNotification::Item(stalker_engine::items::ItemId(102)))
        );
        assert_eq!(state.tick_queued_notification(), None);
        assert_eq!(
            state.tick_queued_notification(),
            None,
            "identical items separate"
        );
        assert_eq!(
            state.tick_queued_notification(),
            Some(HudNotification::Item(stalker_engine::items::ItemId(102)))
        );
    }

    /// `PlatformUtil.recordFrame()`'s recovered sample arithmetic, elapsed
    /// scaling included: 60 frames observed over 1500 ms publish 90, not 40.
    #[test]
    fn the_fps_sample_replays_the_recovered_arithmetic() {
        let mut state = HudState::default();
        assert_eq!(state.frames_per_second, 30, "the recovered boot value");
        for _ in 0..60 {
            state.record_frame(500);
        }
        assert_eq!(state.frames_since_sample, 60);
        state.record_frame(1_500);
        assert_eq!(state.frames_per_second, 90);
        assert_eq!(state.frames_since_sample, 0);
        assert_eq!(state.fps_sample_start_wall, 1_500);
    }
}
