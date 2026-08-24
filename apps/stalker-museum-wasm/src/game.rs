//! Browser frontend for the live gameplay slice.
//!
//! [`ModernGame`] owns a `GameSession` over a user-supplied JAR and feeds the
//! same resident renderer the museum uses: the static level comes from the
//! generalized `stalker_present::world_render_bundle`, the per-frame dynamic
//! state from `Presentation::extract_game_frame`. Input crosses the engine's
//! `InputCommand` boundary as JSON; nothing in the page simulates gameplay.
//!
//! What stays here is browser-specific plumbing only: JSON marshalling, the
//! shared-Rc frame driver the render loop polls, and the recovered bitmap-font
//! glyph projection the dialogue overlay draws from (`BitmapFont`'s atlas
//! rectangles and advances; slot text stays glyph-encoded exactly as shipped).

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;
use std::sync::Arc;

use serde::Serialize;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::HtmlCanvasElement;

use stalker_audio::director::{AudioDirectorEvent, HazardAudio, ScreenKind};
use stalker_content::{ContentDatabase, ContentFingerprint, LanguageSet, LevelId};
use stalker_engine::{
    AudibleHazard, GameConfig, GameEvent, GameSession, HostCommand, InputCommand, InspectionCamera,
    SaveGame,
};
use stalker_formats::data_pack::DataPack;
use stalker_present::driver::{apply_resident_scene_policy, GamePresenter, PrimitiveRoles};
use stalker_present::hud::HudState;
use stalker_present::pack::ChromePack;
use stalker_present::screens::{ChromeAction, ChromeInput, PlayChrome};
use stalker_present::surface::Surface;
use stalker_present::{GameFrame, Presentation};
use stalker_scene::compose::LevelModelAsset;

use crate::{array_string, start_scene_viewer, Viewer};

fn hazard_audio(hazard: Option<AudibleHazard>) -> Option<HazardAudio> {
    hazard.map(|hazard| match hazard {
        AudibleHazard::Anomaly => HazardAudio::Anomaly,
        AudibleHazard::Radiation { class } => HazardAudio::Radiation { class },
    })
}

fn member_map(members: &js_sys::Map) -> Result<BTreeMap<String, Vec<u8>>, JsValue> {
    let mut files = BTreeMap::new();
    let entries = members.entries();
    loop {
        let step = entries
            .next()
            .map_err(|_| JsValue::from_str("the member map is not iterable"))?;
        if step.done() {
            break;
        }
        let pair = js_sys::Array::from(&step.value());
        let name = pair
            .get(0)
            .as_string()
            .ok_or_else(|| JsValue::from_str("a member name is not a string"))?;
        files.insert(name, js_sys::Uint8Array::new(&pair.get(1)).to_vec());
    }
    Ok(files)
}

fn boot_snapshot() -> stalker_engine::GameSnapshot {
    stalker_engine::GameSnapshot {
        content_fingerprint: ContentFingerprint([0; 32]),
        now_milliseconds: 0,
        random_state: 0,
        paused: false,
        flags: BTreeSet::new(),
        dialogue_phases: BTreeMap::new(),
        inventory: Vec::new(),
        next_inventory_item_id: 1,
        quest_items: Vec::new(),
        money: 0,
        attributes: BTreeMap::new(),
        entity_triggers: BTreeMap::new(),
        unlocked_locations: BTreeSet::new(),
        closed_locations: BTreeSet::new(),
        repeatable_locations: BTreeSet::new(),
        pending_travel_location: None,
        pending_encounter: None,
        ending_triggered: false,
        level: None,
        gameplay: None,
        entities: Vec::new(),
        active_dialogue: None,
    }
}

fn chrome_input(code: &str) -> Option<ChromeInput> {
    Some(match code {
        "ArrowLeft" | "KeyA" | "Digit4" => ChromeInput::Left,
        "ArrowRight" | "KeyD" | "Digit6" => ChromeInput::Right,
        "ArrowUp" | "KeyW" | "Digit2" => ChromeInput::Up,
        "ArrowDown" | "Digit8" => ChromeInput::Down,
        "KeyS" => ChromeInput::Sort,
        "KeyZ" => ChromeInput::OpenPda,
        "WheelUp" => ChromeInput::ScrollPrevious,
        "WheelDown" => ChromeInput::ScrollNext,
        "Space" | "Enter" | "NumpadEnter" | "Digit5" => ChromeInput::Fire,
        "Escape" | "KeyQ" | "F1" => ChromeInput::SoftLeft,
        "KeyE" | "F2" => ChromeInput::SoftRight,
        _ => return None,
    })
}

/// The per-frame link between the render loop and the live session. The
/// `Rc` cells are shared with the [`ModernGame`] handle so the page can queue
/// commands and drain events without holding the app.
/// The recovered presentation chrome of one live game: decoded assets, the
/// per-frame latches, the play-flow state machine, and the CPU surface the
/// overlay pass uploads. Shared between the [`ModernGame`] handle (input)
/// and the render loop's [`GameDriver`] (drawing).
pub(crate) struct ChromeContext {
    pack: ChromePack,
    surface: Surface,
    hud: HudState,
    flow: PlayChrome,
    /// The browser game's one save slot. Menus and page controls derive
    /// availability from this actual value; there is no parallel boolean.
    save_slot: Option<SaveGame>,
    level_map: Option<Arc<stalker_scene::LevelMap>>,
    /// The render loop's last timestamp, so input handling shares one wall
    /// clock with drawing (`performance.now()` milliseconds).
    wall_now_ms: i64,
    /// Whether [`Self::surface`] has been repainted since the overlay pass
    /// last took a copy. The GPU texture is a view of this surface, so every
    /// composite refreshes it first and no frame can present a screen the
    /// flow has already left.
    overlay_dirty: bool,
}

impl ChromeContext {
    /// Whether the engine session should advance this frame; menus and the
    /// opening narrative freeze the world exactly as the original modes do.
    pub(crate) fn gameplay_active(&self) -> bool {
        self.flow.gameplay_active()
    }

    /// One chrome paint (`GameCanvas.paint`) into the CPU surface.
    fn paint(
        &mut self,
        snapshot: &stalker_engine::GameSnapshot,
        wall_now: i64,
        letov_easter_egg: bool,
    ) {
        let save_available = self.save_slot.is_some();
        stalker_present::screens::paint_chrome(
            &mut self.flow,
            &mut self.surface,
            &self.pack,
            &mut self.hud,
            &stalker_present::screens::PlayChromeFrame {
                save_available,
                letov_easter_egg,
                snapshot,
                level_map: self.level_map.as_deref(),
                wall_now,
            },
        );
        self.overlay_dirty = true;
    }

    /// `Canvas.serviceRepaints()`: run the paint the last activation posted,
    /// so a key can never overtake its own screen's first render. The
    /// browser delivers `keydown` immediately while paints wait for
    /// `requestAnimationFrame`; MIDP puts both in one serialized queue.
    fn service_repaint(
        &mut self,
        snapshot: &stalker_engine::GameSnapshot,
        wall_now: i64,
        letov_easter_egg: bool,
    ) {
        if self.flow.repaint_pending() {
            self.paint(snapshot, wall_now, letov_easter_egg);
        }
    }

    /// The active screen as the shared audio director names it.
    fn screen_kind(&self) -> ScreenKind {
        self.flow.screen.audio_kind()
    }
}

/// What the page's *uploaded* scene is, shared between the [`ModernGame`]
/// handle and the render loop's [`GameDriver`].
///
/// The recovered `LOAD_LOCATION` arm moves the campaign to another level
/// inside `GameSession::advance`, but the page's models, textures, partitions
/// and live primitives were decoded and uploaded once, for one level. Every
/// level numbers its sections from zero, so a stale partition table answers
/// happily for section 0 of the level it is not holding — arriving in l1s0
/// draws l0s0. One shared record of what is actually resident is what lets
/// the render loop notice and the page reload.
pub(crate) struct PlayResidency {
    /// `None` until `start_player` has uploaded a scene.
    resident: Option<stalker_present::driver::ResidentLevel>,
    /// The level the campaign arrived in while `resident` stayed uploaded.
    pending_reload: Option<stalker_content::LevelId>,
}

impl PlayResidency {
    fn autumn_camp_visible(&self, snapshot: &stalker_engine::GameSnapshot) -> bool {
        self.resident
            .as_ref()
            .is_some_and(|resident| resident.autumn_camp_visible(snapshot))
    }

    fn is_autumn_camp(&self) -> bool {
        self.resident
            .as_ref()
            .is_some_and(stalker_present::driver::ResidentLevel::is_autumn_camp)
    }
}

pub(crate) struct GameDriver {
    session: Rc<RefCell<GameSession>>,
    pending: Rc<RefCell<Vec<InputCommand>>>,
    events: Rc<RefCell<Vec<GameEvent>>>,
    /// The resident scene's level identity and the reload the page owes,
    /// shared with the page-facing handle.
    residency: Rc<RefCell<PlayResidency>>,
    /// The recovered chrome, shared with the page-facing handle.
    chrome: Rc<RefCell<ChromeContext>>,
    /// The shared composition-identity presenter: enemy/character maps,
    /// assembly phase offsets, and partition slots live in `stalker-present`
    /// so the browser and native hosts apply identical per-frame poses.
    presenter: GamePresenter,
    /// Per-primitive hidden flags from the last applied frame's poses.
    hidden_primitives: Vec<bool>,
    /// The latest extracted frame; `None` until the first advanced frame.
    frame: Option<GameFrame>,
    /// The shared playback policy and its WebAudio endpoint.
    audio: Rc<RefCell<crate::audio::PlayAudio>>,
    /// Raised when the recovered ending erases the player profile, so the
    /// page drops its persisted save with it. Shared with the handle.
    discard_save: Rc<std::cell::Cell<bool>>,
}

#[derive(Serialize)]
struct PlayAudioState {
    director: stalker_audio::director::AudioStats,
    sink: crate::audio::SinkStats,
}

#[derive(Serialize)]
struct PlayPumpState {
    hud: Option<stalker_present::GameHud>,
    screen: String,
    pending_level_reload: String,
    audio: PlayAudioState,
    events: Vec<GameEvent>,
}

impl GameDriver {
    pub(crate) fn section_index(&self) -> usize {
        self.frame
            .as_ref()
            .map(|frame| frame.section_index)
            .or_else(|| {
                self.session
                    .borrow()
                    .gameplay()
                    .map(|gameplay| gameplay.current_section)
            })
            .unwrap_or(0)
    }

    pub(crate) fn animation_time_ms(&self) -> f32 {
        self.frame
            .as_ref()
            .map(|frame| frame.animation_time_milliseconds)
            .unwrap_or(0.0)
    }

    /// Whether a resident primitive is hidden this frame (an enemy the
    /// spawn-connection gating does not draw), per the shared presenter.
    pub(crate) fn enemy_primitive_hidden(&self, primitive_index: usize) -> bool {
        self.hidden_primitives
            .get(primitive_index)
            .copied()
            .unwrap_or(false)
    }
}

impl crate::App {
    /// Hands the chrome surface to the overlay pass whenever it has been
    /// repainted since the last upload.
    ///
    /// Every composite calls this — the swapchain frame and every capture —
    /// so the pixels that reach the screen always show the screen the flow
    /// is actually on, including a screen activated by a key that landed
    /// between two animation frames.
    pub(crate) fn sync_chrome_overlay(&self) {
        let (Some(game), Some(overlay)) = (self.game.as_ref(), self.overlay.as_ref()) else {
            return;
        };
        let Ok(mut chrome) = game.chrome.try_borrow_mut() else {
            return;
        };
        if !chrome.overlay_dirty {
            return;
        }
        overlay.update(&self.queue, chrome.surface.rgba());
        chrome.overlay_dirty = false;
    }

    /// Advances the live session and applies its dynamic state to the
    /// resident scene: one engine frame, then camera pose, enemy positions,
    /// and the fixed-pose freeze for enemies and type-4 characters.
    pub(crate) fn update_game(&mut self, timestamp_ms: f64) {
        let Some(game) = self.game.as_mut() else {
            return;
        };
        let wall_now = timestamp_ms.max(0.0) as i64;
        let mut chrome = game.chrome.borrow_mut();
        chrome.wall_now_ms = wall_now;
        let commands: Vec<InputCommand> = game.pending.borrow_mut().drain(..).collect();
        let advance = chrome.gameplay_active();
        let mut audio_ops = Vec::new();
        let mut snapshot = {
            let mut session = game.session.borrow_mut();
            if advance {
                let snapshot = session.snapshot();
                apply_resident_scene_policy(
                    &mut session,
                    game.residency.borrow().resident.as_ref(),
                    &snapshot,
                    &mut [],
                );
                match session.advance(timestamp_ms.max(0.0) as u64, commands) {
                    Ok(mut events) => {
                        let snapshot = session.snapshot();
                        apply_resident_scene_policy(
                            &mut session,
                            game.residency.borrow().resident.as_ref(),
                            &snapshot,
                            &mut events.game,
                        );
                        let snapshot = session.snapshot();
                        chrome.hud.observe(&events.game, &snapshot, wall_now);
                        // The recovered DEATH/ENDING expiries: the world
                        // reports them and the flow performs
                        // `unloadGameplayAndReturnToMenu`. The ending also
                        // erases the player profile, whose store half is the
                        // page's IndexedDB entry.
                        if chrome
                            .flow
                            .observe_events(&events.game)
                            .contains(&stalker_present::screens::ChromeAction::DiscardSave)
                        {
                            let was_available = chrome.save_slot.take().is_some();
                            chrome.flow.save_slot_changed(was_available, false);
                            game.discard_save.set(true);
                        }
                        // Audio and vibration host commands feed the shared
                        // director; the save/url commands stay with the
                        // page's explicit flows.
                        {
                            let mut audio = game.audio.borrow_mut();
                            for command in events.host {
                                match command {
                                    HostCommand::PlayAudio { asset, volume } => {
                                        audio.director.play(&asset, volume, &mut audio_ops)
                                    }
                                    HostCommand::StopAudio => audio.director.stop(&mut audio_ops),
                                    HostCommand::Vibrate { milliseconds } => {
                                        audio.director.vibrate(milliseconds, &mut audio_ops)
                                    }
                                    HostCommand::PersistSave | HostCommand::OpenUrl { .. } => {}
                                }
                            }
                        }
                        game.events.borrow_mut().extend(events.game);
                    }
                    Err(error) => {
                        web_sys::console::error_1(&JsValue::from_str(&format!(
                            "game frame failed: {error}"
                        )));
                    }
                }
            }
            session.snapshot()
        };
        // Observe after the engine advance so arriving at or leaving the
        // first camp changes its background loop in this same frame.
        let audio_event = {
            let screen = chrome.screen_kind();
            let visible = game.residency.borrow().autumn_camp_visible(&snapshot);
            let hazard = matches!(
                screen,
                ScreenKind::Narrative | ScreenKind::Playing | ScreenKind::List
            )
            .then(|| hazard_audio(game.session.borrow().audible_hazard()))
            .flatten();
            let mut audio = game.audio.borrow_mut();
            audio
                .director
                .observe_hazard(hazard, wall_now.max(0) as u64, &mut audio_ops);
            audio
                .director
                .observe_context(screen, visible, wall_now.max(0) as u64, &mut audio_ops)
        };
        if audio_event == Some(AudioDirectorEvent::DeathMusicFinished) {
            game.session.borrow_mut().trigger_death_music_game_over();
            chrome.flow.show_death_music_game_over();
            snapshot = game.session.borrow_mut().snapshot();
        }
        // The sink reaches into browser APIs, and a JavaScript exception
        // raised inside a wasm import traps the module without unwinding a
        // single Rust destructor. A `RefMut` held across that call would stay
        // taken for the rest of the page's life and every later entry point
        // would panic on it, turning one lost frame into a dead game, so the
        // chrome borrow is released around the call and retaken after it.
        drop(chrome);
        game.audio.borrow_mut().apply(&audio_ops);
        let mut chrome = game.chrome.borrow_mut();
        // Rasterize this frame's recovered chrome; the overlay pass picks it
        // up from `sync_chrome_overlay` before anything composites.
        let letov_easter_egg = game.audio.borrow().director.letov_easter_egg_active()
            || game.residency.borrow().is_autumn_camp();
        chrome.paint(&snapshot, wall_now, letov_easter_egg);
        // The paint side's engine commands (the narrative scroll ran out)
        // queue for the next frame's advance, exactly as the original's
        // paint latch is consumed by the next update.
        game.pending
            .borrow_mut()
            .extend(chrome.flow.take_engine_commands());
        drop(chrome);
        // The campaign may have crossed into another level inside the advance
        // above (map travel, the kobold jump, a new game started elsewhere).
        // Nothing below may touch the resident scene until the page has
        // re-decoded and re-uploaded for it: the frame's section index,
        // camera and enemy poses are all the arrived level's, and the
        // resident partition table is the previous level's.
        {
            let mut residency = game.residency.borrow_mut();
            if let Some(arrived) = residency
                .resident
                .as_ref()
                .and_then(|resident| resident.stale_against(&snapshot))
            {
                residency.pending_reload = Some(arrived);
                return;
            }
        }
        if !advance {
            return;
        }
        let Some(frame) = Presentation::extract_game_frame(&snapshot) else {
            return;
        };
        // One shared pose computation for both hosts (`GamePresenter`).
        game.hidden_primitives.fill(false);
        for pose in game.presenter.frame_poses(&frame) {
            if let Some(slot) = game.hidden_primitives.get_mut(pose.primitive_index) {
                *slot = pose.hidden;
            }
            if let Some(live) = self
                .live_primitives
                .get_mut(pose.primitive_index)
                .and_then(Option::as_mut)
            {
                live.phase_offset_ms = pose.phase_offset_ms;
            }
            if let Some(translation) = pose.translation {
                stalker_gpu::set_live_translation(
                    &mut self.live_primitives,
                    &mut self.transforms,
                    pose.primitive_index,
                    translation,
                );
            }
            if let Some(orientation) = pose.orientation {
                stalker_gpu::set_live_orientation(
                    &mut self.live_primitives,
                    &mut self.transforms,
                    pose.primitive_index,
                    orientation,
                );
            }
        }
        let bounds = self
            .level_partitions
            .as_ref()
            .and_then(|partitions| partitions.section(frame.section_index))
            .map(|partition| partition.bounds)
            .unwrap_or(self.scene.bounds);
        self.bounds = bounds;
        self.camera.apply_inspection_pose(
            bounds,
            InspectionCamera {
                position: frame.camera.position,
                yaw_degrees: frame.camera.yaw_degrees,
                pitch_degrees: frame.camera.pitch_degrees,
                free_flight: false,
            },
        );
        game.frame = Some(frame);
    }
}

/// One dialogue line, resolved from its localization key to the recovered
/// slot and the glyph run a DOM renderer can draw through the original
/// atlas. The projection itself is the shared `stalker_present::text` layer.
#[derive(Debug, Serialize)]
struct DialogueLine {
    key: String,
    slot: Option<usize>,
    speaker: String,
    glyphs: Vec<stalker_present::text::GlyphRect>,
}

#[derive(Debug, Serialize)]
struct DialogueOverlay {
    active: bool,
    dialogue: Option<String>,
    finished: bool,
    speech: Vec<DialogueLine>,
    choices: Vec<DialogueLine>,
}

fn dialogue_line(pack: &DataPack, font_index: usize, speaker: &str, key: &str) -> DialogueLine {
    let slot = stalker_present::text::key_slot(key);
    DialogueLine {
        key: key.to_owned(),
        slot,
        speaker: speaker.to_owned(),
        glyphs: slot
            .zip(pack.fonts.get(font_index))
            .map(|(slot, font)| stalker_present::text::glyph_run(&pack.text, font, slot))
            .unwrap_or_default(),
    }
}

/// Interactive recovered chrome while the complete game tree is still being
/// fetched. It owns the real Rust menu flow and pixels; the browser merely
/// presents its RGBA surface until [`ModernGame::finish_boot`] adopts the
/// state and attaches the resident scene.
#[wasm_bindgen]
pub struct PlayBoot {
    files: BTreeMap<String, Vec<u8>>,
    chrome: ChromeContext,
    audio: crate::audio::PlayAudio,
    /// Engine-bound actions selected before the full session exists. This is
    /// normally empty while browsing the main menu, but it matters when a
    /// player starts/skips the narrative before a slow level fetch finishes.
    pending_engine: Vec<InputCommand>,
}

#[wasm_bindgen]
impl PlayBoot {
    #[wasm_bindgen(constructor)]
    pub fn new(members: js_sys::Map) -> Result<PlayBoot, JsValue> {
        let files = member_map(&members)?;
        let languages = LanguageSet::discover(files.keys().map(String::as_str), &|name| {
            files.get(name).cloned()
        })
        .map_err(|error| JsValue::from_str(&error.to_string()))?;
        let mut pack = ChromePack::load(&|name| files.get(name).cloned(), languages)
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        if let Some(default) = pack.languages().default_language().cloned() {
            pack.set_locale(&default.tag, &|name| files.get(name).cloned())
                .map_err(|error| JsValue::from_str(&error.to_string()))?;
        }
        let mut flow = PlayChrome::new();
        flow.set_save_transfer(true);
        flow.set_languages(pack.languages().tags());
        flow.set_locale(pack.locale_tag());
        let audio = crate::audio::PlayAudio::from_members(&files);
        Ok(Self {
            files,
            chrome: ChromeContext {
                pack,
                surface: Surface::new(
                    stalker_present::FAITHFUL_LOGICAL_WIDTH,
                    stalker_present::FAITHFUL_LOGICAL_HEIGHT,
                ),
                hud: HudState::default(),
                flow,
                save_slot: None,
                level_map: None,
                wall_now_ms: 0,
                overlay_dirty: false,
            },
            audio,
            pending_engine: Vec::new(),
        })
    }

    pub fn configure_settings(
        &mut self,
        sound: bool,
        vibration: bool,
        aim_assist: bool,
        auto_reload: bool,
        recoil: bool,
        auto_pickup: bool,
    ) {
        self.chrome.flow.set_settings(
            sound,
            vibration,
            aim_assist,
            auto_reload,
            recoil,
            auto_pickup,
        );
        let mut ops = Vec::new();
        self.audio
            .director
            .apply_settings(sound, vibration, &mut ops);
        self.audio.apply(&ops);
    }

    pub fn set_locale(&mut self, tag: String) -> Result<(), JsValue> {
        let outcome = self
            .chrome
            .pack
            .set_locale(&tag, &|name| self.files.get(name).cloned())
            .map_err(|error| JsValue::from_str(&error.to_string()));
        self.chrome.flow.set_locale(self.chrome.pack.locale_tag());
        outcome
    }

    pub fn menu_text(&mut self, text: String) -> bool {
        self.audio.sink.resume_from_gesture();
        let mut ops = Vec::new();
        let consumed = self.audio.director.menu_text_input(&text, &mut ops);
        self.audio.apply(&ops);
        consumed
    }

    pub fn chrome_key(&mut self, code: String) -> Result<String, JsValue> {
        let Some(input) = chrome_input(&code) else {
            return Ok(r#"{"handled":false,"action":"none"}"#.to_owned());
        };
        self.audio.sink.resume_from_gesture();
        let snapshot = boot_snapshot();
        let letov_easter_egg = self.audio.director.letov_easter_egg_active();
        self.chrome
            .service_repaint(&snapshot, self.chrome.wall_now_ms, letov_easter_egg);
        let actions = self.chrome.flow.handle_input_with_easter(
            input,
            self.chrome.save_slot.is_some(),
            letov_easter_egg,
            Some(&snapshot),
            Some(&self.chrome.pack),
            &mut self.chrome.hud.dialogue,
            self.chrome.wall_now_ms,
        );
        let mut page_action = "none".to_owned();
        let mut ops = Vec::new();
        for action in actions {
            match action {
                ChromeAction::StartNewGame => page_action = "new_game".to_owned(),
                ChromeAction::RestoreSave => page_action = "restore_save".to_owned(),
                ChromeAction::PersistSave => page_action = "persist_save".to_owned(),
                ChromeAction::DiscardSave => page_action = "discard_save".to_owned(),
                ChromeAction::SetFullscreen { fullscreen } => {
                    page_action = format!("set_fullscreen:{}", i8::from(fullscreen))
                }
                ChromeAction::UploadSave => page_action = "upload_save".to_owned(),
                ChromeAction::DownloadSave => page_action = "download_save".to_owned(),
                ChromeAction::ApplySettings {
                    sound,
                    vibration,
                    aim_assist: _,
                    auto_reload: _,
                    recoil: _,
                    auto_pickup: _,
                } => self
                    .audio
                    .director
                    .apply_settings(sound, vibration, &mut ops),
                ChromeAction::PersistSettings {
                    sound,
                    vibration,
                    aim_assist,
                    auto_reload,
                    recoil,
                    auto_pickup,
                    locale,
                } => {
                    self.audio
                        .director
                        .apply_settings(sound, vibration, &mut ops);
                    page_action = format!(
                        r#"persist_settings:{}{}{}{}{}{}{locale}"#,
                        i8::from(sound),
                        i8::from(vibration),
                        i8::from(aim_assist),
                        i8::from(auto_reload),
                        i8::from(recoil),
                        i8::from(auto_pickup)
                    );
                }
                ChromeAction::SelectLocale { tag } => {
                    if let Err(error) = self.set_locale(tag) {
                        web_sys::console::error_1(&error);
                    }
                }
                ChromeAction::Engine(command) => self.pending_engine.push(command),
                ChromeAction::ActivateItem { .. }
                | ChromeAction::DeactivateItem { .. }
                | ChromeAction::SortInventory
                | ChromeAction::UpgradeAttribute { .. } => {}
            }
        }
        let screen = self.chrome.screen_kind();
        let _ = self.audio.director.observe_context(
            screen,
            false,
            self.chrome.wall_now_ms.max(0) as u64,
            &mut ops,
        );
        self.audio.apply(&ops);
        Ok(format!(r#"{{"handled":true,"action":"{page_action}"}}"#))
    }

    pub fn frame_rgba(&mut self, wall_now_ms: f64) -> Vec<u8> {
        self.chrome.wall_now_ms = wall_now_ms.max(0.0) as i64;
        let snapshot = boot_snapshot();
        let letov_easter_egg = self.audio.director.letov_easter_egg_active();
        self.chrome
            .paint(&snapshot, self.chrome.wall_now_ms, letov_easter_egg);
        self.pending_engine
            .extend(self.chrome.flow.take_engine_commands());
        self.chrome.surface.rgba().to_vec()
    }

    pub fn chrome_screen(&self) -> String {
        self.chrome.flow.screen.name().to_owned()
    }

    pub fn locale(&self) -> String {
        self.chrome.pack.locale_tag().to_owned()
    }

    pub fn set_fullscreen(&mut self, fullscreen: bool) {
        self.chrome.flow.set_fullscreen(fullscreen);
    }

    pub fn has_save(&self) -> bool {
        self.chrome.save_slot.is_some()
    }

    pub fn install_save_bytes(&mut self, bytes: &[u8]) -> Result<(), JsValue> {
        let save =
            SaveGame::from_bytes(bytes).map_err(|error| JsValue::from_str(&error.to_string()))?;
        let was_available = self.chrome.save_slot.replace(save).is_some();
        self.chrome.flow.save_slot_changed(was_available, true);
        Ok(())
    }

    pub fn discard_save(&mut self) {
        let was_available = self.chrome.save_slot.take().is_some();
        self.chrome.flow.save_slot_changed(was_available, false);
    }

    /// Resumes the boot-owned context from a trusted pointer gesture. The
    /// same context and scheduled sources transfer into [`ModernGame`].
    pub fn resume_audio(&mut self) {
        self.audio.sink.resume_from_gesture();
    }

    pub fn host_hidden(&mut self) {
        let mut ops = Vec::new();
        self.audio.director.stop_all(&mut ops);
        self.audio.apply(&ops);
    }

    pub fn audio_stats_json(&self) -> Result<String, JsValue> {
        serde_json::to_string(&PlayAudioState {
            director: self.audio.director.stats(),
            sink: self.audio.sink.stats(),
        })
        .map_err(|error| JsValue::from_str(&error.to_string()))
    }
}

/// Browser handle for one live game over a user-supplied original archive.
///
/// The session, dialogue machine, campaign context, and saves all live in
/// `stalker-engine`; rendering goes through the same resident viewer as the
/// museum. This type only marshals commands, snapshots, and glyph runs.
#[wasm_bindgen]
pub struct ModernGame {
    session: Rc<RefCell<GameSession>>,
    content: Arc<ContentDatabase>,
    level: LevelId,
    pending: Rc<RefCell<Vec<InputCommand>>>,
    events: Rc<RefCell<Vec<GameEvent>>>,
    chrome: Rc<RefCell<ChromeContext>>,
    audio: Rc<RefCell<crate::audio::PlayAudio>>,
    /// The one record of what the page has uploaded, shared with the render
    /// loop. See [`PlayResidency`].
    residency: Rc<RefCell<PlayResidency>>,
    /// Model-derived interaction bounds belonging to the resident scene.
    /// Engine saves and fresh sessions deliberately do not persist renderer
    /// metadata, so the browser must reinstall these after either operation.
    resident_interactive_bounds: Rc<RefCell<Vec<Vec<Option<stalker_scene::Bounds>>>>>,
    /// See [`GameDriver::discard_save`].
    discard_save: Rc<std::cell::Cell<bool>>,
}

fn build_modern_game(
    files: BTreeMap<String, Vec<u8>>,
    boot: Option<PlayBoot>,
) -> Result<ModernGame, JsValue> {
    let content = Arc::new(
        ContentDatabase::import_members(files)
            .map_err(|error| JsValue::from_str(&error.to_string()))?,
    );
    let level = stalker_engine::locations::new_game_level();
    let mut session = GameSession::new(Arc::clone(&content), GameConfig::default())
        .map_err(|error| JsValue::from_str(&error.to_string()))?;
    session
        .load_level(&level)
        .map_err(|error| JsValue::from_str(&error.to_string()))?;
    let level_map = session.level_world().map(|world| Arc::clone(world.map()));
    let inherited_boot = boot.is_some();
    let mut pending_engine = Vec::new();
    let (chrome, audio) = if let Some(mut boot) = boot {
        boot.chrome.level_map = level_map;
        // The boot pack was built from the members the first paint needs, and
        // the PDA maps are deliberately not among them: they are half a
        // megabyte of pictures nobody looks at until they open the device.
        // They arrive with the rest of the content, so they join the pack
        // here rather than holding up the menu.
        boot.chrome.pack.pda_maps = stalker_present::pda::PdaMaps::from_content(&content);
        boot.audio.add_background_content(&content);
        pending_engine = boot.pending_engine;
        (
            Rc::new(RefCell::new(boot.chrome)),
            Rc::new(RefCell::new(boot.audio)),
        )
    } else {
        let pack = ChromePack::from_content(&content)
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        let mut flow = PlayChrome::new();
        flow.set_save_transfer(true);
        (
            Rc::new(RefCell::new(ChromeContext {
                pack,
                surface: Surface::new(
                    stalker_present::FAITHFUL_LOGICAL_WIDTH,
                    stalker_present::FAITHFUL_LOGICAL_HEIGHT,
                ),
                hud: HudState::default(),
                flow,
                save_slot: None,
                level_map,
                wall_now_ms: 0,
                overlay_dirty: false,
            })),
            Rc::new(RefCell::new(crate::audio::PlayAudio::new(&content))),
        )
    };
    let game = ModernGame {
        session: Rc::new(RefCell::new(session)),
        content,
        level,
        pending: Rc::new(RefCell::new(pending_engine)),
        events: Rc::new(RefCell::new(Vec::new())),
        chrome,
        audio,
        residency: Rc::new(RefCell::new(PlayResidency {
            resident: None,
            pending_reload: None,
        })),
        resident_interactive_bounds: Rc::new(RefCell::new(Vec::new())),
        discard_save: Rc::new(std::cell::Cell::new(false)),
    };
    if !inherited_boot {
        {
            let mut chrome = game.chrome.borrow_mut();
            let tags = chrome.pack.languages().tags();
            chrome.flow.set_languages(tags);
            let seeded = chrome.pack.locale_tag().to_owned();
            chrome.flow.set_locale(&seeded);
        }
        if let Some(default) = game.content.languages().default_language() {
            let _ = game.set_locale(default.tag.clone());
        }
    }
    let aim_assist = game.chrome.borrow().flow.aim_assist_enabled();
    game.session.borrow_mut().set_aim_assist(aim_assist);
    let auto_reload = game.chrome.borrow().flow.auto_reload_enabled();
    game.session.borrow_mut().set_auto_reload(auto_reload);
    let recoil = game.chrome.borrow().flow.recoil_enabled();
    game.session.borrow_mut().set_recoil_enabled(recoil);
    let auto_pickup = game.chrome.borrow().flow.auto_pickup_enabled();
    game.session.borrow_mut().set_auto_pickup(auto_pickup);
    Ok(game)
}

/// Shows a panic on the page instead of only in the console.
///
/// A wasm panic is an abort: the frame never unwinds, so any `RefCell` the
/// aborted call was holding stays borrowed and every later call panics too —
/// the game simply stops responding. The first message is the one worth
/// reporting, so it goes on screen where a player can copy it, and later
/// messages never overwrite it.
///
/// One hook for every entry point. Installing a second one from a viewer
/// start would replace this one, which is exactly how the play page came to
/// report its panics only to the console.
pub(crate) fn install_panic_hook() {
    use std::sync::Once;
    static INSTALLED: Once = Once::new();
    INSTALLED.call_once(|| {
        std::panic::set_hook(Box::new(|panic| {
            console_error_panic_hook::hook(panic);
            let Some(document) = web_sys::window().and_then(|window| window.document()) else {
                return;
            };
            let message = format!("{panic}");
            if let Ok(Some(panel)) = document.query_selector("[data-play-panic]") {
                if panel.text_content().unwrap_or_default().is_empty() {
                    panel.set_text_content(Some(&message));
                    if let Some(element) = panel.dyn_ref::<web_sys::HtmlElement>() {
                        element.set_hidden(false);
                    }
                }
                return;
            }
            // The museum's viewers have no panel; their loading node is the
            // one place a visitor is already looking.
            if let Ok(Some(loading)) =
                document.query_selector("[data-viewer-loading], [data-level-loading]")
            {
                loading.set_text_content(Some(&format!("viewer panic: {message}")));
            }
        }));
    });
}

#[wasm_bindgen]
impl ModernGame {
    /// Imports the play content and starts a fresh campaign through the
    /// recovered new-game path (`resetForNewGame` + `loadLocation`), which
    /// opens in l0s0 — the page has no say in where a campaign begins.
    ///
    /// `members` maps a member name to its bytes: the page fetched them out
    /// of the unpacked tree, one file per member, so nothing here unpacks an
    /// archive. The language tree rides along inside it, which is how the
    /// engine comes to know which languages exist.
    #[wasm_bindgen(constructor)]
    pub fn new(members: js_sys::Map) -> Result<ModernGame, JsValue> {
        install_panic_hook();
        build_modern_game(member_map(&members)?, None)
    }

    /// Adopts an already interactive boot menu after the full content tree
    /// has arrived. The exact cursor, child window, settings, locale, hidden
    /// code, and save-slot state continue into the resident game.
    #[wasm_bindgen(js_name = finishBoot)]
    pub fn finish_boot(members: js_sys::Map, boot: PlayBoot) -> Result<ModernGame, JsValue> {
        build_modern_game(member_map(&members)?, Some(boot))
    }

    /// The level the page's uploaded scene actually is, or an empty string
    /// before the first `start_player`.
    ///
    /// This is not the same fact as the level the campaign is playing. The
    /// page draws the former and the engine simulates the latter, and the
    /// recovered `LOAD_LOCATION` arm can change the latter mid-frame.
    pub fn resident_level(&self) -> String {
        self.residency
            .borrow()
            .resident
            .as_ref()
            .map(|resident| resident.level().as_str().to_owned())
            .unwrap_or_default()
    }

    /// Optional semantic identity of the page's uploaded scene. This is empty
    /// for retail bundles and `autumn_camp` for the hidden `l1s4` replacement.
    pub fn resident_scene_variant(&self) -> String {
        self.residency
            .borrow()
            .resident
            .as_ref()
            .and_then(|resident| resident.scene_variant())
            .unwrap_or_default()
            .to_owned()
    }

    /// The level the campaign has arrived in while the page still holds the
    /// previous one, or an empty string while the two agree.
    ///
    /// Non-empty means the render loop has stopped applying frames and the
    /// page owes a `start_player` over the new level's assets. It keeps
    /// answering until that happens, so the page — not the engine — decides
    /// when the reload runs, and one dropped animation frame cannot lose it.
    pub fn pending_level_reload(&self) -> String {
        self.residency
            .borrow()
            .pending_reload
            .as_ref()
            .map(|level| level.as_str().to_owned())
            .unwrap_or_default()
    }

    /// Every language the content offers, as
    /// `[{"tag","code","source_archive","recovered","reviewed"},…]` in the
    /// order the settings row cycles them.
    ///
    /// Provenance is carried because offered, recovered and reviewed are
    /// three separate facts: a translated language is offered to the player
    /// while still being an unreviewed machine translation, and the page has
    /// no business inferring that from a tag.
    pub fn locales_json(&self) -> String {
        let entries: Vec<String> = self
            .content
            .languages()
            .iter()
            .map(|language| {
                format!(
                    r#"{{"tag":"{}","code":"{}","source_archive":"{}","recovered":{},"reviewed":{}}}"#,
                    language.tag,
                    language.code,
                    language.source_archive(),
                    language.is_recovered(),
                    language.reviewed()
                )
            })
            .collect();
        format!("[{}]", entries.join(","))
    }

    /// The language a fresh profile opens in, for a page that has no
    /// persisted record to restore. The content tree names it.
    pub fn default_locale(&self) -> String {
        self.content
            .languages()
            .default_language()
            .map(|language| language.tag.clone())
            .unwrap_or_default()
    }

    /// The language currently drawn.
    pub fn locale(&self) -> String {
        self.chrome.borrow().flow.locale().to_owned()
    }

    /// Loads one language into the running pack and records the choice on the
    /// flow, so the settings row and the pixels agree. Call right after
    /// construction to restore a persisted choice.
    ///
    /// The flow is resynced from the pack whether the load succeeded or not:
    /// a row naming a language the pack never loaded is worse than a row that
    /// refuses to move.
    pub fn set_locale(&self, tag: String) -> Result<(), JsValue> {
        let mut chrome = self.chrome.borrow_mut();
        let ChromeContext { pack, flow, .. } = &mut *chrome;
        let outcome = pack
            .set_locale_from_content(&self.content, &tag)
            .map_err(|error| JsValue::from_str(&error.to_string()));
        flow.set_locale(pack.locale_tag());
        chrome.overlay_dirty = true;
        outcome
    }

    /// Whether the recovered ending erased the player profile since the last
    /// call. The page drops its persisted save when this is true, so the
    /// main menu does not offer Continue again after a reload.
    pub fn take_discard_save(&self) -> bool {
        self.discard_save.replace(false)
    }

    /// Whether the one real save slot is occupied.
    pub fn has_save(&self) -> bool {
        self.chrome.borrow().save_slot.is_some()
    }

    /// Seeds the persisted sound/vibration settings: the chrome boot screen
    /// (the ENABLE_SOUND confirmation when sound is on, exactly as the
    /// original asks on every such boot) and the audio director's recovered
    /// gates. Call right after construction, before the first frame.
    pub fn configure_settings(
        &self,
        sound: bool,
        vibration: bool,
        aim_assist: bool,
        auto_reload: bool,
        recoil: bool,
        auto_pickup: bool,
    ) {
        self.chrome.borrow_mut().flow.set_settings(
            sound,
            vibration,
            aim_assist,
            auto_reload,
            recoil,
            auto_pickup,
        );
        self.session.borrow_mut().set_aim_assist(aim_assist);
        self.session.borrow_mut().set_auto_reload(auto_reload);
        self.session.borrow_mut().set_recoil_enabled(recoil);
        self.session.borrow_mut().set_auto_pickup(auto_pickup);
        let mut audio = self.audio.borrow_mut();
        let mut ops = Vec::new();
        audio.director.apply_settings(sound, vibration, &mut ops);
        audio.apply(&ops);
    }

    /// Feeds actual typed text to the shared main-menu hidden-code detector.
    /// A matching prefix is consumed before its letters reach menu bindings.
    pub fn menu_text(&self, text: String) -> bool {
        let mut audio = self.audio.borrow_mut();
        audio.sink.resume_from_gesture();
        let was_active = audio.director.letov_easter_egg_active();
        let mut ops = Vec::new();
        let consumed = audio.director.menu_text_input(&text, &mut ops);
        audio.apply(&ops);
        let activated = !was_active && audio.director.letov_easter_egg_active();
        drop(audio);
        if activated {
            let level = self
                .session
                .borrow()
                .level_world()
                .map(|world| world.level_id().clone());
            if level
                .as_ref()
                .is_some_and(|level| level.as_str() == "levels/l1")
            {
                self.residency.borrow_mut().pending_reload = level;
            }
        }
        consumed
    }

    /// Routes one keyboard code through the recovered chrome flow. Returns
    /// `{"handled": bool, "action": "none"|"new_game"|"persist_save"|"restore_save"|"exit"}`;
    /// unhandled keys stay with the page's aim/command mapping.
    pub fn chrome_key(&self, code: String) -> Result<String, JsValue> {
        // Every key is a user gesture: resume an autoplay-gated context.
        // Menu music was already scheduled when the menu opened.
        self.audio.borrow_mut().sink.resume_from_gesture();
        let input = match code.as_str() {
            "ArrowLeft" | "KeyA" | "Digit4" => ChromeInput::Left,
            "ArrowRight" | "KeyD" | "Digit6" => ChromeInput::Right,
            "ArrowUp" | "KeyW" | "Digit2" => ChromeInput::Up,
            "ArrowDown" | "Digit8" => ChromeInput::Down,
            "KeyS" => ChromeInput::Sort,
            "KeyZ" => ChromeInput::OpenPda,
            "WheelUp" => ChromeInput::ScrollPrevious,
            "WheelDown" => ChromeInput::ScrollNext,
            "Space" | "Enter" | "NumpadEnter" | "Digit5" => ChromeInput::Fire,
            "Escape" | "KeyQ" | "F1" => ChromeInput::SoftLeft,
            "KeyE" | "F2" => ChromeInput::SoftRight,
            _ => return Ok(r#"{"handled":false,"action":"none"}"#.to_owned()),
        };
        // Main-menu chrome never reads the live world. Building its complete
        // gameplay snapshot here is both unnecessary and expensive once the
        // background level import has finished; the lightweight boot flow
        // already proves the menu can be driven from this empty snapshot.
        let gameplay_active = self.chrome.borrow().flow.gameplay_active();
        let snapshot = if gameplay_active {
            self.session.borrow_mut().snapshot()
        } else {
            boot_snapshot()
        };
        let letov_easter_egg = self.audio.borrow().director.letov_easter_egg_active()
            || self.residency.borrow().is_autumn_camp();
        let mut chrome = self.chrome.borrow_mut();
        // The device delivers `paint` and `keyPressed` through one
        // serialized event queue, so the repaint `showScreen` posts at
        // activation always runs before the next key. `keydown` arrives here
        // outside the animation frame, so the owed paint runs now instead.
        let wall_now_ms = chrome.wall_now_ms;
        chrome.service_repaint(&snapshot, wall_now_ms, letov_easter_egg);
        let mode = snapshot.gameplay.as_ref().map(|gameplay| gameplay.mode);
        // In free play the directional keys belong to the recovered aim
        // model the engine owns; chrome takes them only on its own screens.
        if !chrome.flow.captures_input(mode)
            && matches!(
                input,
                ChromeInput::Left
                    | ChromeInput::Right
                    | ChromeInput::Up
                    | ChromeInput::Down
                    | ChromeInput::Sort
            )
        {
            return Ok(r#"{"handled":false,"action":"none"}"#.to_owned());
        }
        let ChromeContext {
            pack,
            hud,
            flow,
            save_slot,
            wall_now_ms,
            ..
        } = &mut *chrome;
        let save_available = save_slot.is_some();
        let actions = flow.handle_input_with_easter(
            input,
            save_available,
            letov_easter_egg,
            Some(&snapshot),
            Some(pack),
            &mut hud.dialogue,
            *wall_now_ms,
        );
        let mut page_action = "none".to_owned();
        let mut reset = false;
        let mut settings_change: Option<(bool, bool, bool, bool, bool, bool, bool)> = None;
        for action in actions {
            match action {
                ChromeAction::Engine(command) => self.pending.borrow_mut().push(command),
                ChromeAction::StartNewGame => {
                    reset = true;
                    page_action = "new_game".to_owned();
                }
                ChromeAction::RestoreSave => page_action = "restore_save".to_owned(),
                ChromeAction::PersistSave => page_action = "persist_save".to_owned(),
                ChromeAction::SetFullscreen { fullscreen } => {
                    page_action = format!("set_fullscreen:{}", i8::from(fullscreen))
                }
                ChromeAction::UploadSave => page_action = "upload_save".to_owned(),
                ChromeAction::DownloadSave => page_action = "download_save".to_owned(),
                ChromeAction::ApplySettings {
                    sound,
                    vibration,
                    aim_assist,
                    auto_reload,
                    recoil,
                    auto_pickup,
                } => {
                    settings_change = Some((
                        sound,
                        vibration,
                        aim_assist,
                        auto_reload,
                        recoil,
                        auto_pickup,
                        false,
                    ));
                }
                ChromeAction::PersistSettings {
                    sound,
                    vibration,
                    aim_assist,
                    auto_reload,
                    recoil,
                    auto_pickup,
                    locale,
                } => {
                    settings_change = Some((
                        sound,
                        vibration,
                        aim_assist,
                        auto_reload,
                        recoil,
                        auto_pickup,
                        true,
                    ));
                    page_action = format!(
                        r#"persist_settings:{}{}{}{}{}{}{locale}"#,
                        i8::from(sound),
                        i8::from(vibration),
                        i8::from(aim_assist),
                        i8::from(auto_reload),
                        i8::from(recoil),
                        i8::from(auto_pickup)
                    );
                }
                // The language row: reload the text table and font faces of
                // the running pack, which the host owns because it owns the
                // archive.
                ChromeAction::SelectLocale { tag } => {
                    let ChromeContext { pack, flow, .. } = &mut *chrome;
                    if let Err(error) = pack.set_locale_from_content(&self.content, &tag) {
                        web_sys::console::error_1(&JsValue::from_str(&format!(
                            "language change failed: {error}"
                        )));
                    }
                    // The row follows the pack either way: a refused load
                    // leaves it where the pixels actually are.
                    let seeded = pack.locale_tag().to_owned();
                    flow.set_locale(&seeded);
                    chrome.overlay_dirty = true;
                }
                ChromeAction::DiscardSave => page_action = "discard_save".to_owned(),
                // The recovered equipment toggle and attribute upgrade,
                // applied synchronously to the engine session exactly as
                // the original key handler calls into GameState.
                ChromeAction::ActivateItem { slot } => {
                    if let Err(error) = self.session.borrow_mut().use_item_in_slot(slot) {
                        web_sys::console::error_1(&JsValue::from_str(&format!(
                            "activate item failed: {error}"
                        )));
                    }
                }
                ChromeAction::DeactivateItem { slot } => {
                    if let Err(error) = self.session.borrow_mut().deactivate_item_in_slot(slot) {
                        web_sys::console::error_1(&JsValue::from_str(&format!(
                            "deactivate item failed: {error}"
                        )));
                    }
                }
                ChromeAction::SortInventory => {
                    if let Err(error) = self.session.borrow_mut().sort_inventory() {
                        web_sys::console::error_1(&JsValue::from_str(&format!(
                            "sort inventory failed: {error}"
                        )));
                    }
                }
                ChromeAction::UpgradeAttribute { attribute_index } => {
                    if let Err(error) = self.session.borrow_mut().upgrade_attribute(attribute_index)
                    {
                        web_sys::console::error_1(&JsValue::from_str(&format!(
                            "attribute upgrade failed: {error}"
                        )));
                    }
                }
            }
        }
        // `MainMenuScreen.activate` starts the menu track inside the key
        // handler that opened it, not on a later paint. Observing the edge
        // only from the frame loop loses the cue whenever a screen is
        // entered and left between two animation frames, so the edge is
        // taken here as well; the director ignores a repeated screen.
        let screen = chrome.screen_kind();
        drop(chrome);
        {
            let mut audio = self.audio.borrow_mut();
            let mut ops = Vec::new();
            let visible = self.residency.borrow().autumn_camp_visible(&snapshot);
            let hazard = matches!(
                screen,
                ScreenKind::Narrative | ScreenKind::Playing | ScreenKind::List
            )
            .then(|| hazard_audio(self.session.borrow().audible_hazard()))
            .flatten();
            audio.director.observe_hazard(
                hazard,
                self.chrome.borrow().wall_now_ms.max(0) as u64,
                &mut ops,
            );
            let audio_event = audio.director.observe_context(
                screen,
                visible,
                self.chrome.borrow().wall_now_ms.max(0) as u64,
                &mut ops,
            );
            audio.apply(&ops);
            drop(audio);
            if audio_event == Some(AudioDirectorEvent::DeathMusicFinished) {
                self.session.borrow_mut().trigger_death_music_game_over();
                self.chrome.borrow_mut().flow.show_death_music_game_over();
            }
        }
        if let Some((sound, vibration, aim_assist, auto_reload, recoil, auto_pickup, _persist)) =
            settings_change
        {
            // The recovered live application: the gates flip immediately and
            // disabling sound stops the channel.
            let mut audio = self.audio.borrow_mut();
            let mut ops = Vec::new();
            audio.director.apply_settings(sound, vibration, &mut ops);
            audio.apply(&ops);
            drop(audio);
            self.session.borrow_mut().set_aim_assist(aim_assist);
            self.session.borrow_mut().set_auto_reload(auto_reload);
            self.session.borrow_mut().set_recoil_enabled(recoil);
            self.session.borrow_mut().set_auto_pickup(auto_pickup);
        }
        if reset {
            // Reset the campaign in place through the recovered new-game
            // path; the resident scene stays loaded.
            self.reset_session()?;
        }
        Ok(format!(r#"{{"handled":true,"action":"{page_action}"}}"#))
    }

    fn reset_session(&self) -> Result<(), JsValue> {
        let mut fresh = GameSession::new(Arc::clone(&self.content), GameConfig::default())
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        fresh
            .load_level(&self.level)
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        fresh.set_aim_assist(self.chrome.borrow().flow.aim_assist_enabled());
        fresh.set_auto_reload(self.chrome.borrow().flow.auto_reload_enabled());
        fresh.set_recoil_enabled(self.chrome.borrow().flow.recoil_enabled());
        fresh.set_auto_pickup(self.chrome.borrow().flow.auto_pickup_enabled());
        let resident_matches = self
            .residency
            .borrow()
            .resident
            .as_ref()
            .is_some_and(|resident| resident.level() == &self.level);
        if resident_matches {
            fresh.configure_interactive_visual_bounds(
                self.resident_interactive_bounds.borrow().clone(),
            );
        }
        let mut chrome = self.chrome.borrow_mut();
        chrome.level_map = fresh.level_world().map(|world| Arc::clone(world.map()));
        chrome.hud = HudState::default();
        *self.session.borrow_mut() = fresh;
        self.pending.borrow_mut().clear();
        self.events.borrow_mut().clear();
        Ok(())
    }

    /// The rasterized chrome overlay of the last frame, for tests.
    pub fn chrome_rgba(&self) -> Vec<u8> {
        self.chrome.borrow().surface.rgba().to_vec()
    }

    /// The active chrome screen name, for tests and page state.
    pub fn chrome_screen(&self) -> String {
        self.chrome.borrow().flow.screen.name().to_owned()
    }

    pub fn set_fullscreen(&self, fullscreen: bool) {
        self.chrome.borrow_mut().flow.set_fullscreen(fullscreen);
    }

    /// Grants an item through the recovered `addInventoryItem` rules — the
    /// state-changing hook the browser play test uses to seed the equipment
    /// screen with something equippable.
    pub fn give_item(&self, raw_item_id: i16) -> Result<(), JsValue> {
        self.session
            .borrow_mut()
            .give_item(stalker_engine::items::ItemId(raw_item_id))
            .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    /// Jumps the chrome flow straight into gameplay (the archival page's
    /// direct-start affordance and the test hook). Queues the narrative
    /// dismissal too, so a fresh campaign skipped this way leaves the
    /// engine's OPENING_NARRATIVE mode; other modes ignore the command.
    pub fn chrome_skip_to_play(&self) {
        self.chrome.borrow_mut().flow.skip_to_play();
        self.pending
            .borrow_mut()
            .push(InputCommand::DismissNarrative);
    }

    /// The generalized static bundle for the loaded level, extracted from the
    /// live game's own `LevelWorld` -- the same path the museum inspection
    /// adapts to.
    pub fn render_bundle_json(&self) -> Result<String, JsValue> {
        let session = self.session.borrow();
        let letov = self.audio.borrow().director.letov_easter_egg_active()
            || self.residency.borrow().is_autumn_camp();
        let bundle = stalker_present::session_render_bundle(&session, letov)
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        serde_json::to_string(&bundle).map_err(|error| JsValue::from_str(&error.to_string()))
    }

    pub fn asset_bytes(&self, name: String) -> Result<Vec<u8>, JsValue> {
        self.content
            .asset(&name)
            .map(|asset| asset.bytes().to_vec())
            .ok_or_else(|| JsValue::from_str(&format!("archive asset {name} is absent")))
    }

    /// Queues engine input commands (a JSON array of `InputCommand`) for the
    /// next simulated frame.
    pub fn queue_input_json(&self, commands_json: String) -> Result<(), JsValue> {
        let commands: Vec<InputCommand> = serde_json::from_str(&commands_json)
            .map_err(|error| JsValue::from_str(&format!("invalid input commands: {error}")))?;
        self.pending.borrow_mut().extend(commands);
        Ok(())
    }

    /// `InputState.clearMappedKeyFlags()`: the page lost the keyboard (blur,
    /// a hidden document, a chrome screen taking the keys), so no direction
    /// key is held any more. The recovered hold timestamps live in the
    /// engine, so the page cannot drop them on its own.
    pub fn release_aim_keys(&self) {
        self.session.borrow_mut().release_aim_keys();
    }

    /// Routes a pointer gesture to the autoplay-gated audio context (keys
    /// go through `chrome_key`).
    pub fn resume_audio(&self) {
        self.audio.borrow_mut().sink.resume_from_gesture();
    }

    /// The recovered `hideNotify`/`pauseApp` behavior: a hidden page stops
    /// whatever is sounding.
    pub fn host_hidden(&self) {
        let mut audio = self.audio.borrow_mut();
        let mut ops = Vec::new();
        audio.director.stop_all(&mut ops);
        audio.apply(&ops);
    }

    /// The honest audio state: the shared director's counters plus the
    /// WebAudio sink's readiness, for the page panel and the browser tests.
    pub fn audio_stats_json(&self) -> Result<String, JsValue> {
        let audio = self.audio.borrow();
        serde_json::to_string(&PlayAudioState {
            director: audio.director.stats(),
            sink: audio.sink.stats(),
        })
        .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    /// One browser-animation-frame transfer. Diagnostic methods remain
    /// available independently, but the live page should not cross the WASM
    /// boundary and parse a separate JSON document for each panel.
    pub fn pump_state_json(&self) -> Result<String, JsValue> {
        let snapshot = self.session.borrow_mut().snapshot();
        let audio = self.audio.borrow();
        let state = PlayPumpState {
            hud: Presentation::extract_game_hud(&snapshot),
            screen: self.chrome.borrow().flow.screen.name().to_owned(),
            pending_level_reload: self
                .residency
                .borrow()
                .pending_reload
                .as_ref()
                .map(|level| level.as_str().to_owned())
                .unwrap_or_default(),
            audio: PlayAudioState {
                director: audio.director.stats(),
                sink: audio.sink.stats(),
            },
            events: self.events.borrow_mut().drain(..).collect(),
        };
        serde_json::to_string(&state).map_err(|error| JsValue::from_str(&error.to_string()))
    }

    /// Drains the game events accumulated by simulated frames since the last
    /// call, in frame order.
    pub fn drain_events_json(&self) -> Result<String, JsValue> {
        let events: Vec<GameEvent> = self.events.borrow_mut().drain(..).collect();
        serde_json::to_string(&events).map_err(|error| JsValue::from_str(&error.to_string()))
    }

    /// The engine's complete public snapshot -- the test and debugging hook.
    pub fn snapshot_json(&self) -> Result<String, JsValue> {
        serde_json::to_string(&self.session.borrow_mut().snapshot())
            .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    /// The per-frame dynamic render state derived from the snapshot.
    pub fn game_frame_json(&self) -> Result<String, JsValue> {
        let snapshot = self.session.borrow_mut().snapshot();
        serde_json::to_string(&Presentation::extract_game_frame(&snapshot))
            .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    /// The minimal honest HUD numbers.
    pub fn hud_json(&self) -> Result<String, JsValue> {
        let snapshot = self.session.borrow_mut().snapshot();
        serde_json::to_string(&Presentation::extract_game_hud(&snapshot))
            .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    /// The active dialogue as ledger keys/slots plus recovered glyph runs:
    /// speech through font 0 and choices through font 1, the recovered
    /// speech/unselected-option faces (`drawDialogueTitle` /
    /// `drawDialogueOptions`).
    pub fn dialogue_json(&self) -> Result<String, JsValue> {
        let session = self.session.borrow();
        // The pack the chrome draws from, so the overlay follows the chosen
        // language like every other screen.
        let chrome = self.chrome.borrow();
        let view = session
            .dialogue_view()
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        let overlay = match view {
            None => DialogueOverlay {
                active: false,
                dialogue: None,
                finished: false,
                speech: Vec::new(),
                choices: Vec::new(),
            },
            Some(view) => DialogueOverlay {
                active: true,
                dialogue: Some(view.dialogue.as_str().to_owned()),
                finished: view.finished,
                speech: view
                    .speech
                    .iter()
                    .map(|speech| {
                        dialogue_line(
                            &chrome.pack.data,
                            0,
                            speech.speaker.as_str(),
                            speech.text.as_str(),
                        )
                    })
                    .collect(),
                choices: view
                    .choices
                    .iter()
                    .map(|choice| dialogue_line(&chrome.pack.data, 1, "", choice.text.as_str()))
                    .collect(),
            },
        };
        serde_json::to_string(&overlay).map_err(|error| JsValue::from_str(&error.to_string()))
    }

    /// The original bitmap-font atlas as PNG bytes (font 0 is the highlight
    /// face, font 1 the regular face).
    /// The bitmap-font atlas of the **chosen** language as PNG bytes (font 0
    /// is the highlight face, font 1 the regular face).
    ///
    /// This reads the pack the chrome draws from rather than a copy of the
    /// archive's own `d`, so it follows a language change. A second parsed
    /// copy here would go stale the moment the settings row moved.
    pub fn font_atlas_png(&self, font_index: usize) -> Result<Vec<u8>, JsValue> {
        self.chrome
            .borrow()
            .pack
            .data
            .fonts
            .get(font_index)
            .map(|font| font.atlas.to_png())
            .ok_or_else(|| JsValue::from_str(&format!("archive font {font_index} is absent")))
    }

    pub fn font_metrics_json(&self, font_index: usize) -> Result<String, JsValue> {
        let chrome = self.chrome.borrow();
        let font =
            chrome.pack.data.fonts.get(font_index).ok_or_else(|| {
                JsValue::from_str(&format!("archive font {font_index} is absent"))
            })?;
        serde_json::to_string(&stalker_present::text::font_metrics(
            &chrome.pack.data.text,
            font,
        ))
        .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    /// Serializes the current campaign without changing the save slot.
    pub fn save_bytes(&self) -> Result<Vec<u8>, JsValue> {
        let save = self.session.borrow_mut().save();
        save.to_bytes()
            .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    /// Saves the current campaign into the one slot and returns its bytes.
    pub fn save_current(&self) -> Result<Vec<u8>, JsValue> {
        let save = self.session.borrow_mut().save();
        let bytes = save
            .to_bytes()
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        let mut chrome = self.chrome.borrow_mut();
        let was_available = chrome.save_slot.replace(save).is_some();
        chrome.flow.save_slot_changed(was_available, true);
        Ok(bytes)
    }

    /// Validates and installs an uploaded save without loading its campaign.
    pub fn install_save_bytes(&self, bytes: Vec<u8>) -> Result<(), JsValue> {
        let save =
            SaveGame::from_bytes(&bytes).map_err(|error| JsValue::from_str(&error.to_string()))?;
        let mut probe = GameSession::new(Arc::clone(&self.content), GameConfig::default())
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        probe
            .restore(save.clone())
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        let mut chrome = self.chrome.borrow_mut();
        let was_available = chrome.save_slot.replace(save).is_some();
        chrome.flow.save_slot_changed(was_available, true);
        Ok(())
    }

    /// Serializes the actual save slot for Download Save.
    pub fn save_slot_bytes(&self) -> Result<Vec<u8>, JsValue> {
        self.chrome
            .borrow()
            .save_slot
            .as_ref()
            .ok_or_else(|| JsValue::from_str("no saved game"))?
            .to_bytes()
            .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    /// Clears the one save slot.
    pub fn discard_save(&self) {
        let mut chrome = self.chrome.borrow_mut();
        let was_available = chrome.save_slot.take().is_some();
        chrome.flow.save_slot_changed(was_available, false);
    }

    /// Restores a `SaveGame`.
    ///
    /// A save from another level used to be refused here, because the
    /// resident renderer holds one level's scene and drawing the restored
    /// campaign over it would be wrong. The refusal compared against the
    /// level the handle was *constructed* with, which stops being the
    /// resident level the moment the campaign travels, so it both refused
    /// legitimate saves and let the real mismatch through. The residency
    /// record answers that question now: restoring into another level marks
    /// the reload the page owes, exactly as arriving there by map travel
    /// does.
    pub fn restore_save(&self) -> Result<(), JsValue> {
        let save = self
            .chrome
            .borrow()
            .save_slot
            .clone()
            .ok_or_else(|| JsValue::from_str("no saved game"))?;
        let resident_level = self
            .residency
            .borrow()
            .resident
            .as_ref()
            .map(|resident| resident.level().clone());
        let mut session = self.session.borrow_mut();
        session
            .restore(save)
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        let restored_level = session.level_world().map(|world| world.level_id().clone());
        if restored_level == resident_level {
            session.configure_interactive_visual_bounds(
                self.resident_interactive_bounds.borrow().clone(),
            );
        }
        Ok(())
    }

    /// Starts the shared resident level renderer at the canvas's physical
    /// resolution, driven by this live session. The recovered 176x208 chrome
    /// remains a separate nearest-sampled overlay. Asset arrays follow the
    /// museum editor convention: exact archive names, browser-decoded images.
    #[allow(clippy::too_many_arguments)]
    pub async fn start_player(
        &self,
        canvas: HtmlCanvasElement,
        model_names: js_sys::Array,
        texture_names: js_sys::Array,
        model_formats: js_sys::Array,
        model_data: js_sys::Array,
        animation_data: js_sys::Array,
        texture_images: js_sys::Array,
        material_texture_images: js_sys::Array,
        sprite_texture_names: js_sys::Array,
        sprite_texture_images: js_sys::Array,
    ) -> Result<Viewer, JsValue> {
        let (scene, texture_array, live_primitives, sky_primitives, partitions, driver) = self
            .assemble_player(
                model_names,
                texture_names,
                model_formats,
                model_data,
                animation_data,
                texture_images,
                material_texture_images,
                sprite_texture_names,
                sprite_texture_images,
            )?;
        let viewer = start_scene_viewer(
            canvas,
            scene,
            texture_array,
            live_primitives,
            sky_primitives,
            Some(partitions),
            None,
            Some(driver),
            None,
        )
        .await?;
        // Live play follows JSR-184's default back-face culling. The museum's
        // inspection viewer remains explicitly two-sided.
        viewer.set_show_back_faces(false);
        Ok(viewer)
    }

    /// Reloads the running play viewer's scene in place — same canvas, same
    /// device, same render loop. The page calls this when the campaign has
    /// changed the resident scene (another level, or an in-place restage):
    /// there is never a second canvas or an unpainted frame.
    #[allow(clippy::too_many_arguments)]
    pub fn reload_player(
        &self,
        viewer: &Viewer,
        model_names: js_sys::Array,
        texture_names: js_sys::Array,
        model_formats: js_sys::Array,
        model_data: js_sys::Array,
        animation_data: js_sys::Array,
        texture_images: js_sys::Array,
        material_texture_images: js_sys::Array,
        sprite_texture_names: js_sys::Array,
        sprite_texture_images: js_sys::Array,
    ) -> Result<(), JsValue> {
        let (scene, texture_array, live_primitives, sky_primitives, partitions, driver) = self
            .assemble_player(
                model_names,
                texture_names,
                model_formats,
                model_data,
                animation_data,
                texture_images,
                material_texture_images,
                sprite_texture_names,
                sprite_texture_images,
            )?;
        viewer.replace_play_scene_internal(
            scene,
            &texture_array,
            live_primitives,
            sky_primitives,
            Some(partitions),
            driver,
        )
    }

    /// The shared assembly both entry points run: archive assets to a
    /// composed scene, presenter, residency bookkeeping, and the game
    /// driver that will advance the session each frame.
    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    fn assemble_player(
        &self,
        model_names: js_sys::Array,
        texture_names: js_sys::Array,
        model_formats: js_sys::Array,
        model_data: js_sys::Array,
        animation_data: js_sys::Array,
        texture_images: js_sys::Array,
        material_texture_images: js_sys::Array,
        sprite_texture_names: js_sys::Array,
        sprite_texture_images: js_sys::Array,
    ) -> Result<
        (
            stalker_scene::Scene,
            js_sys::Array,
            Vec<Option<crate::LivePrimitive>>,
            Vec<bool>,
            crate::LevelPartitions,
            GameDriver,
        ),
        JsValue,
    > {
        let bundle: stalker_present::LevelRenderBundle =
            serde_json::from_str(&self.render_bundle_json()?)
                .map_err(|error| JsValue::from_str(&error.to_string()))?;
        let asset_count = model_names.length();
        if texture_names.length() != asset_count
            || model_formats.length() != asset_count
            || model_data.length() != asset_count
            || animation_data.length() != asset_count
            || texture_images.length() != asset_count
            || material_texture_images.length() != asset_count
        {
            return Err(JsValue::from_str(
                "player model, texture, format, data, action, and image arrays disagree",
            ));
        }
        let mut assets = HashMap::new();
        for index in 0..asset_count {
            let model_name = array_string(&model_names, index, "model name")?;
            let texture_name = array_string(&texture_names, index, "texture name")?;
            let format = array_string(&model_formats, index, "model format")?;
            let bytes = model_data
                .get(index)
                .dyn_into::<js_sys::Uint8Array>()
                .map_err(|_| JsValue::from_str(&format!("model data {index} is not Uint8Array")))?
                .to_vec();
            let scene = match format.as_str() {
                "z1" => stalker_scene::from_z1(&bytes),
                "m3g" => stalker_scene::from_m3g(&bytes),
                "mascot-character" => {
                    let action = animation_data
                        .get(index)
                        .dyn_into::<js_sys::Uint8Array>()
                        .map_err(|_| {
                            JsValue::from_str(&format!(
                                "character action data {index} is not Uint8Array"
                            ))
                        })?
                        .to_vec();
                    let texture = bundle.assets[index as usize]
                        .material_textures
                        .iter()
                        .flatten()
                        .next()
                        .ok_or_else(|| {
                            JsValue::from_str(&format!(
                                "ported character {model_name} has no texture"
                            ))
                        })?;
                    stalker_scene::from_mascot(&bytes, texture, [256, 256], Some(&action))
                        .and_then(stalker_scene::port_mascot_character_to_m3g)
                }
                _ => {
                    return Err(JsValue::from_str(&format!(
                        "unsupported player model format {format}"
                    )))
                }
            }
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
            let per_material_images = material_texture_images
                .get(index)
                .dyn_into::<js_sys::Array>()
                .map_err(|_| {
                    JsValue::from_str(&format!("material texture images {index} is not an Array"))
                })?;
            assets.insert(
                (model_name, texture_name),
                LevelModelAsset {
                    scene: Rc::new(scene),
                    texture_override_image: Some(texture_images.get(index)),
                    material_texture_images: (0..per_material_images.length())
                        .map(|image_index| Some(per_material_images.get(image_index)))
                        .collect(),
                },
            );
        }
        if sprite_texture_names.length() != sprite_texture_images.length() {
            return Err(JsValue::from_str(
                "player sprite texture names and images disagree",
            ));
        }
        let mut sprite_textures = HashMap::new();
        for index in 0..sprite_texture_names.length() {
            sprite_textures.insert(
                array_string(&sprite_texture_names, index, "sprite texture name")?,
                sprite_texture_images.get(index),
            );
        }
        let assembled = stalker_scene::compose::assemble_level_scene(
            &bundle.manifest,
            &assets,
            &sprite_textures,
        )
        .map_err(|error| JsValue::from_str(&error.to_string()))?;
        let interactive_bounds = assembled.interactive_character_bounds();
        self.session
            .borrow_mut()
            .configure_interactive_visual_bounds(interactive_bounds.clone());
        *self.resident_interactive_bounds.borrow_mut() = interactive_bounds;
        let primitive_roles = PrimitiveRoles::from(&assembled);
        let texture_array = js_sys::Array::new();
        for image in assembled.texture_images {
            texture_array.push(&image.unwrap_or(JsValue::UNDEFINED));
        }
        let base_phase_offsets_ms = assembled
            .live_primitives
            .iter()
            .map(|live| live.as_ref().map_or(0.0, |live| live.phase_offset_ms))
            .collect();
        let primitive_count = assembled.scene.primitives.len();
        let speaker_bodies = self
            .session
            .borrow()
            .level_world()
            .map(stalker_present::speaker_bodies)
            .unwrap_or_default();
        let presenter = GamePresenter::new(
            primitive_roles,
            base_phase_offsets_ms,
            &assembled.partitions,
            primitive_count,
            speaker_bodies,
        );
        // The scene about to be uploaded *is* this bundle's level, and the
        // chrome's recovered level map (the connection reticle reads it) is
        // the session's. Recording both here covers the boot upload and every
        // later one the reload latch asks for, through one path.
        {
            let mut residency = self.residency.borrow_mut();
            residency.resident = Some(stalker_present::driver::ResidentLevel::of_bundle(&bundle));
            residency.pending_reload = None;
        }
        {
            let snapshot = self.session.borrow_mut().snapshot();
            apply_resident_scene_policy(
                &mut self.session.borrow_mut(),
                self.residency.borrow().resident.as_ref(),
                &snapshot,
                &mut [],
            );
        }
        {
            let session = self.session.borrow();
            self.chrome.borrow_mut().level_map =
                session.level_world().map(|world| Arc::clone(world.map()));
        }
        // Adopting a newly uploaded resident can change derived scene policy
        // without another engine tick (notably, autumn_camp removes the
        // weapon). Repaint now so the first composited frame cannot carry the
        // previous level's pistol and HUD for one browser animation frame.
        {
            let snapshot = self.session.borrow_mut().snapshot();
            let letov_easter_egg = self.audio.borrow().director.letov_easter_egg_active()
                || self.residency.borrow().is_autumn_camp();
            let mut chrome = self.chrome.borrow_mut();
            let wall_now = chrome.wall_now_ms;
            chrome.paint(&snapshot, wall_now, letov_easter_egg);
        }
        let driver = GameDriver {
            session: Rc::clone(&self.session),
            pending: Rc::clone(&self.pending),
            events: Rc::clone(&self.events),
            residency: Rc::clone(&self.residency),
            chrome: Rc::clone(&self.chrome),
            presenter,
            hidden_primitives: vec![false; primitive_count],
            frame: None,
            audio: Rc::clone(&self.audio),
            discard_save: Rc::clone(&self.discard_save),
        };
        Ok((
            assembled.scene,
            texture_array,
            assembled.live_primitives,
            assembled.sky_primitives,
            assembled.partitions,
            driver,
        ))
    }
}
