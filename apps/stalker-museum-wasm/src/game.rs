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
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use serde::Serialize;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::HtmlCanvasElement;

use stalker_content::{ContentDatabase, LevelId};
use stalker_engine::{
    GameConfig, GameEvent, GameSession, InputCommand, InspectionCamera, SaveGame,
};
use stalker_formats::data_pack::DataPack;
use stalker_present::{world_render_bundle, GameFrame, Presentation};
use stalker_scene::compose::LevelModelAsset;

use crate::{array_string, start_scene_viewer, Viewer};

/// The per-frame link between the render loop and the live session. The
/// `Rc` cells are shared with the [`ModernGame`] handle so the page can queue
/// commands and drain events without holding the app.
pub(crate) struct GameDriver {
    session: Rc<RefCell<GameSession>>,
    pending: Rc<RefCell<Vec<InputCommand>>>,
    events: Rc<RefCell<Vec<GameEvent>>>,
    /// Per-primitive enemy identity from the shared composition: the enemy
    /// index within the primitive's owning section.
    enemy_primitives: Vec<Option<usize>>,
    /// Per-primitive type-4 character identity from the shared composition.
    character_primitives: Vec<bool>,
    /// Assembly-time phase offsets, so the per-frame freeze can hold each
    /// enemy and character at its recovered pose while the world clock runs.
    base_phase_offsets_ms: Vec<f32>,
    /// Partition slot (position in `LevelPartitions::sections`) per primitive.
    primitive_slots: Vec<Option<usize>>,
    /// The latest extracted frame; `None` until the first advanced frame.
    frame: Option<GameFrame>,
    /// Partition slot of the frame's active section.
    active_slot: Option<usize>,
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

    /// Whether a resident primitive is an enemy the current frame does not
    /// draw: defeated past its death window, or gated behind another spawn
    /// connection. Non-enemy primitives are never hidden here.
    pub(crate) fn enemy_primitive_hidden(&self, primitive_index: usize) -> bool {
        let Some(enemy_index) = self
            .enemy_primitives
            .get(primitive_index)
            .copied()
            .flatten()
        else {
            return false;
        };
        let Some(frame) = self.frame.as_ref() else {
            return false;
        };
        if self.primitive_slots.get(primitive_index).copied().flatten() != self.active_slot {
            // Another section's spawn: section scope already excludes it by
            // range, and its live combat state does not exist this frame.
            return false;
        }
        !frame
            .enemies
            .get(enemy_index)
            .is_some_and(|enemy| enemy.visible)
    }
}

impl crate::App {
    /// Advances the live session and applies its dynamic state to the
    /// resident scene: one engine frame, then camera pose, enemy positions,
    /// and the fixed-pose freeze for enemies and type-4 characters.
    pub(crate) fn update_game(&mut self, timestamp_ms: f64) {
        let Some(game) = self.game.as_mut() else {
            return;
        };
        let commands: Vec<InputCommand> = game.pending.borrow_mut().drain(..).collect();
        let snapshot = {
            let mut session = game.session.borrow_mut();
            match session.advance(timestamp_ms.max(0.0) as u64, commands) {
                Ok(events) => {
                    // Host commands (audio, vibration) are dropped for now:
                    // the play page has no audio host yet.
                    game.events.borrow_mut().extend(events.game);
                }
                Err(error) => {
                    web_sys::console::error_1(&JsValue::from_str(&format!(
                        "game frame failed: {error}"
                    )));
                }
            }
            session.snapshot()
        };
        let Some(frame) = Presentation::extract_game_frame(&snapshot) else {
            return;
        };
        game.active_slot = self.level_partitions.as_ref().and_then(|partitions| {
            partitions
                .sections
                .iter()
                .position(|section| section.index == frame.section_index)
        });
        let world_time_ms = frame.animation_time_milliseconds;
        for (index, live) in self.live_primitives.iter_mut().enumerate() {
            let enemy = game.enemy_primitives.get(index).copied().flatten();
            let character = game
                .character_primitives
                .get(index)
                .copied()
                .unwrap_or(false);
            if enemy.is_none() && !character {
                continue;
            }
            let Some(live) = live.as_mut() else {
                continue;
            };
            // The recovered runtime poses characters at their fixed record
            // frame and enemies through the stance/death pose clock the frame
            // extraction derives; the composed loop is museum presentation.
            // Source time is world time plus phase, so the phase pins it.
            let base = game
                .base_phase_offsets_ms
                .get(index)
                .copied()
                .unwrap_or(0.0);
            live.phase_offset_ms = base - world_time_ms;
            if let Some(enemy_index) = enemy {
                if game.primitive_slots.get(index).copied().flatten() == game.active_slot {
                    if let Some(enemy) = frame.enemies.get(enemy_index) {
                        live.placement.translation = enemy.position;
                        live.phase_offset_ms = enemy.pose_time_ms - world_time_ms;
                    }
                }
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

/// One glyph of a recovered text slot: its atlas source rectangle and the
/// advance that follows it. A negative glyph index draws nothing but still
/// advances by the font's fallback width (`BitmapFont.drawGlyph`).
#[derive(Debug, Serialize)]
struct GlyphRect {
    glyph: i32,
    source_x: i32,
    source_y: i32,
    width: i32,
    advance: i32,
}

/// One dialogue line, resolved from its localization key to the recovered
/// slot and the glyph run the overlay draws through the original atlas.
#[derive(Debug, Serialize)]
struct DialogueLine {
    key: String,
    slot: Option<usize>,
    speaker: String,
    glyphs: Vec<GlyphRect>,
}

#[derive(Debug, Serialize)]
struct DialogueOverlay {
    active: bool,
    dialogue: Option<String>,
    finished: bool,
    speech: Vec<DialogueLine>,
    choices: Vec<DialogueLine>,
}

#[derive(Debug, Serialize)]
struct FontMetrics {
    height: i32,
    spacing: i32,
    fallback_width: i32,
    /// The word-break glyph: the first glyph of the intentionally blank
    /// slot 63, exactly as the recovered wrap uses it.
    space_glyph: Option<i32>,
}

/// The `dialogue-line-<slot>` / `legacy-text-<slot>` key convention of the
/// 395-slot N70 ledger.
fn key_slot(key: &str) -> Option<usize> {
    key.rsplit_once('-')
        .and_then(|(prefix, digits)| {
            matches!(prefix, "dialogue-line" | "legacy-text").then(|| digits.parse().ok())
        })
        .flatten()
}

fn glyph_run(pack: &DataPack, font_index: usize, slot: usize) -> Vec<GlyphRect> {
    let Some(font) = pack.fonts.get(font_index) else {
        return Vec::new();
    };
    let Some(entry) = pack.text.entry(slot) else {
        return Vec::new();
    };
    entry
        .iter()
        .map(|&raw| {
            let mut glyph = i32::from(raw as i8);
            // `BitmapFont`'s wrapped-glyph mask, preserved defect included.
            if glyph <= -13 {
                glyph &= 0xff;
            }
            let spacing = i32::from(font.spacing);
            if glyph < 0 || glyph as usize >= font.glyph_width.len() {
                return GlyphRect {
                    glyph,
                    source_x: 0,
                    source_y: 0,
                    width: 0,
                    advance: i32::from(font.fallback_width) + spacing,
                };
            }
            let index = glyph as usize;
            let width = i32::from(font.glyph_width[index]);
            GlyphRect {
                glyph,
                source_x: i32::from(font.glyph_x[index]),
                source_y: i32::from(font.glyph_y[index]),
                width,
                advance: width + spacing,
            }
        })
        .collect()
}

fn dialogue_line(pack: &DataPack, font_index: usize, speaker: &str, key: &str) -> DialogueLine {
    let slot = key_slot(key);
    DialogueLine {
        key: key.to_owned(),
        slot,
        speaker: speaker.to_owned(),
        glyphs: slot
            .map(|slot| glyph_run(pack, font_index, slot))
            .unwrap_or_default(),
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
    data_pack: DataPack,
}

#[wasm_bindgen]
impl ModernGame {
    /// Imports the archive and starts a fresh campaign on `level_id` through
    /// the recovered new-game path (`resetForNewGame` + `loadLocation`).
    #[wasm_bindgen(constructor)]
    pub fn new(jar_bytes: Vec<u8>, level_id: String) -> Result<ModernGame, JsValue> {
        let content = Arc::new(
            ContentDatabase::import_jar(&jar_bytes)
                .map_err(|error| JsValue::from_str(&error.to_string()))?,
        );
        let level =
            LevelId::new(level_id).map_err(|error| JsValue::from_str(&error.to_string()))?;
        let data_pack = stalker_formats::data_pack::parse(
            content
                .asset("d")
                .ok_or_else(|| JsValue::from_str("archive data pack `d` is absent"))?
                .bytes(),
        )
        .map_err(|error| JsValue::from_str(&format!("archive data pack: {error}")))?;
        let mut session = GameSession::new(Arc::clone(&content), GameConfig::default())
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        session
            .load_level(&level)
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        Ok(Self {
            session: Rc::new(RefCell::new(session)),
            content,
            level,
            pending: Rc::new(RefCell::new(Vec::new())),
            events: Rc::new(RefCell::new(Vec::new())),
            data_pack,
        })
    }

    /// The generalized static bundle for the loaded level, extracted from the
    /// live game's own `LevelWorld` -- the same path the museum inspection
    /// adapts to.
    pub fn render_bundle_json(&self) -> Result<String, JsValue> {
        let session = self.session.borrow();
        let world = session
            .level_world()
            .ok_or_else(|| JsValue::from_str("no level is loaded"))?;
        let bundle = world_render_bundle(
            world,
            session.content(),
            stalker_scene::LevelRuntimeProfile::M3g,
        )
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
                            &self.data_pack,
                            0,
                            speech.speaker.as_str(),
                            speech.text.as_str(),
                        )
                    })
                    .collect(),
                choices: view
                    .choices
                    .iter()
                    .map(|choice| dialogue_line(&self.data_pack, 1, "", choice.text.as_str()))
                    .collect(),
            },
        };
        serde_json::to_string(&overlay).map_err(|error| JsValue::from_str(&error.to_string()))
    }

    /// The original bitmap-font atlas as PNG bytes (font 0 is the highlight
    /// face, font 1 the regular face).
    pub fn font_atlas_png(&self, font_index: usize) -> Result<Vec<u8>, JsValue> {
        self.data_pack
            .fonts
            .get(font_index)
            .map(|font| font.atlas.to_png())
            .ok_or_else(|| JsValue::from_str(&format!("archive font {font_index} is absent")))
    }

    pub fn font_metrics_json(&self, font_index: usize) -> Result<String, JsValue> {
        let font =
            self.data_pack.fonts.get(font_index).ok_or_else(|| {
                JsValue::from_str(&format!("archive font {font_index} is absent"))
            })?;
        serde_json::to_string(&FontMetrics {
            height: i32::from(font.height),
            spacing: i32::from(font.spacing),
            fallback_width: i32::from(font.fallback_width),
            space_glyph: self
                .data_pack
                .text
                .entry(63)
                .and_then(|entry| entry.first())
                .map(|&glyph| i32::from(glyph as i8)),
        })
        .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    /// Serializes the complete game through the engine's `SaveGame` bytes.
    pub fn save_bytes(&self) -> Result<Vec<u8>, JsValue> {
        self.session
            .borrow_mut()
            .save()
            .to_bytes()
            .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    /// Restores a `SaveGame`. The resident renderer holds this level's scene,
    /// so a save from another level is refused instead of drawn wrongly.
    pub fn restore_save_bytes(&self, bytes: Vec<u8>) -> Result<(), JsValue> {
        let save =
            SaveGame::from_bytes(&bytes).map_err(|error| JsValue::from_str(&error.to_string()))?;
        if save.snapshot.level.as_ref() != Some(&self.level) {
            return Err(JsValue::from_str(&format!(
                "save belongs to {:?}, this session plays {}",
                save.snapshot.level.as_ref().map(|level| level.as_str()),
                self.level.as_str()
            )));
        }
        self.session
            .borrow_mut()
            .restore(save)
            .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    /// Starts the shared resident level renderer on the faithful 176x208
    /// logical canvas, driven by this live session. Asset arrays follow the
    /// museum editor convention: exact archive names, browser-decoded images.
    #[allow(clippy::too_many_arguments)]
    pub async fn start_player(
        &self,
        canvas: HtmlCanvasElement,
        model_names: js_sys::Array,
        texture_names: js_sys::Array,
        model_formats: js_sys::Array,
        model_data: js_sys::Array,
        texture_images: js_sys::Array,
        material_texture_images: js_sys::Array,
        sprite_texture_names: js_sys::Array,
        sprite_texture_images: js_sys::Array,
    ) -> Result<Viewer, JsValue> {
        let bundle: stalker_present::LevelRenderBundle =
            serde_json::from_str(&self.render_bundle_json()?)
                .map_err(|error| JsValue::from_str(&error.to_string()))?;
        let asset_count = model_names.length();
        if texture_names.length() != asset_count
            || model_formats.length() != asset_count
            || model_data.length() != asset_count
            || texture_images.length() != asset_count
            || material_texture_images.length() != asset_count
        {
            return Err(JsValue::from_str(
                "player model, texture, format, data, and image arrays disagree",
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
        let texture_array = js_sys::Array::new();
        for image in assembled.texture_images {
            texture_array.push(&image.unwrap_or(JsValue::UNDEFINED));
        }
        let base_phase_offsets_ms = assembled
            .live_primitives
            .iter()
            .map(|live| live.as_ref().map_or(0.0, |live| live.phase_offset_ms))
            .collect();
        let primitive_slots = assembled
            .partitions
            .primitive_slots(assembled.scene.primitives.len());
        let driver = GameDriver {
            session: Rc::clone(&self.session),
            pending: Rc::clone(&self.pending),
            events: Rc::clone(&self.events),
            enemy_primitives: assembled.enemy_primitives,
            character_primitives: assembled.character_primitives,
            base_phase_offsets_ms,
            primitive_slots,
            frame: None,
            active_slot: None,
        };
        start_scene_viewer(
            canvas,
            assembled.scene,
            texture_array,
            assembled.live_primitives,
            assembled.sky_primitives,
            Some(assembled.partitions),
            None,
            None,
            Some(driver),
        )
        .await
    }
}
