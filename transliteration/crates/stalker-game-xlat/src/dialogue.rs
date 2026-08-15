//! Dialogue selection from `GameState`, transliterated.
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.
//!
//! `beginDialogue` is eighteen per-speaker switches that all do the same two
//! things: pick this phase's text-ID array, and index this speaker's
//! layouts-by-phase table. That is expressed here as one table rather than
//! eighteen copies, because the *shape* is identical in every arm and the
//! `dialogue-advance` oracle scenario compares the resulting state for every
//! speaker at every phase.

use crate::game_state::GameState;
use crate::game_state_fields as fields;
use crate::gameplay_input::GameplayInputEffect;
use crate::hud::HudTimingState;
use crate::inventory::{self, item_id};
use crate::map_travel;
use crate::world_mode::{self, WorldMode};
use crate::world_state::World;

/// Persisted per-speaker conversation phase ordinals.
pub mod dialogue_phase {
    pub const EXHAUSTED: i8 = -1;
    pub const PHASE_0: i8 = 0;
    pub const PHASE_1: i8 = 1;
    pub const PHASE_2: i8 = 2;
    pub const PHASE_3: i8 = 3;
    pub const PHASE_4: i8 = 4;
    pub const PHASE_5: i8 = 5;
    pub const PHASE_6: i8 = 6;
}
use crate::world_updates;
use stalker_jvm::{java_array_mut, java_array_ref, JavaResult};

/// `DialogueTriggerCode` -- what an interactive's trigger column means.
///
/// Codes at or below [`trigger_code::SPEAKER_RANGE_LAST`] are merchants or
/// dialogue speakers; 25..=26 and 50..=58 are scripted award/pickup combos;
/// anything above [`trigger_code::DIRECT_ITEM_GRANT_ABOVE`] (or exactly
/// `ItemId.MAP_UNLOCK`) **is** an item ID handed straight to the inventory.
pub mod trigger_code {
    pub const NONE: i16 = 0;
    pub const MERCHANT_BASIC: i16 = 1;
    pub const MERCHANT_STANDARD: i16 = 2;
    pub const MERCHANT_FULL: i16 = 3;
    pub const MERCHANT_LAST: i16 = MERCHANT_FULL;
    pub const SPEAKER_RANGE_FIRST: i16 = super::speaker::FIRST;
    pub const SPEAKER_RANGE_LAST: i16 = super::speaker::LAST;
    pub const PICKUP_HOLLOW_AND_MAGAZINE: i16 = 25;
    pub const AWARD_QUEST_ITEMS_127_140: i16 = 26;
    pub const SCRIPTED_FIRST: i16 = UNLOCK_MAP_AND_PICKUP_131;
    pub const UNLOCK_MAP_AND_PICKUP_131: i16 = 50;
    pub const AWARD_QUEST_ITEMS_140_128: i16 = 51;
    pub const AWARD_127_AND_PICKUP_FLASH: i16 = 52;
    pub const PICKUP_MILITARY_FIRST_AID_KIT: i16 = 53;
    pub const PICKUP_GROZA_OC_14: i16 = 54;
    pub const PICKUP_FIELD_FIRST_AID_KIT: i16 = 55;
    pub const UNLOCK_MAP_AND_PICKUP_BATTERY: i16 = 56;
    pub const PICKUP_AK_47: i16 = 57;
    pub const UNLOCK_MAP_ONLY: i16 = 58;
    pub const SCRIPTED_LAST: i16 = 58;
    pub const DIRECT_ITEM_GRANT_ABOVE: i16 = 126;
}

use crate::quest_reward;

/// `DialogueSpeaker` IDs. `FIRST` is 4 and `LAST` is 21.
pub mod speaker {
    pub const WONK: i16 = 4;
    pub const FENCE: i16 = 5;
    pub const RUSTY: i16 = 6;
    pub const GALOSH: i16 = 7;
    pub const MOLE: i16 = 8;
    pub const PARENT: i16 = 9;
    pub const MUZZLE: i16 = 10;
    pub const GUTALIN: i16 = 11;
    pub const HOSE: i16 = 12;
    pub const BELOMOR: i16 = 13;
    pub const KAINAZOVSKIY: i16 = 14;
    pub const COWARD: i16 = 15;
    pub const WHISTLER: i16 = 16;
    pub const MANIKOVSKIY: i16 = 17;
    pub const CAP: i16 = 18;
    pub const KOBOLD: i16 = 19;
    pub const GHOST: i16 = 20;
    pub const RADIO: i16 = 21;
    pub const FIRST: i16 = 4;
    pub const LAST: i16 = 21;
}

/// Per-speaker phase text-ID tables, in speaker-ID order from `FIRST`.
///
/// Phase counts vary widely -- `rusty` has seven, most have one -- and a phase
/// beyond a speaker's list leaves `dialogueTextIds` null, which is exactly what
/// the original's switch does when no case matches.
fn text_ids_by_phase(state: &GameState, speaker_id: i16) -> Vec<&[i16]> {
    let fields = &state.fields;
    match speaker_id {
        speaker::WONK => vec![fields.wonk_dialogue_text_ids_phase0.as_slice()],
        speaker::FENCE => vec![
            fields.fence_dialogue_text_ids_phase0.as_slice(),
            fields.fence_dialogue_text_ids_phase1.as_slice(),
        ],
        speaker::RUSTY => vec![
            fields.rusty_dialogue_text_ids_phase0.as_slice(),
            fields.rusty_dialogue_text_ids_phase1.as_slice(),
            fields.rusty_dialogue_text_ids_phase2.as_slice(),
            fields.rusty_dialogue_text_ids_phase3.as_slice(),
            fields.rusty_dialogue_text_ids_phase4.as_slice(),
            fields.rusty_dialogue_text_ids_phase5.as_slice(),
            fields.rusty_dialogue_text_ids_phase6.as_slice(),
        ],
        speaker::GALOSH => vec![
            fields.galosh_dialogue_text_ids_phase0.as_slice(),
            fields.galosh_dialogue_text_ids_phase1.as_slice(),
        ],
        speaker::MOLE => vec![fields.mole_dialogue_text_ids_phase0.as_slice()],
        speaker::PARENT => vec![
            fields.parent_dialogue_text_ids_phase0.as_slice(),
            fields.parent_dialogue_text_ids_phase1.as_slice(),
            fields.parent_dialogue_text_ids_phase2.as_slice(),
            fields.parent_dialogue_text_ids_phase3.as_slice(),
            fields.parent_dialogue_text_ids_phase4.as_slice(),
        ],
        speaker::MUZZLE => vec![
            fields.muzzle_dialogue_text_ids_phase0.as_slice(),
            fields.muzzle_dialogue_text_ids_phase1.as_slice(),
            fields.muzzle_dialogue_text_ids_phase2.as_slice(),
            fields.muzzle_dialogue_text_ids_phase3.as_slice(),
        ],
        speaker::GUTALIN => vec![
            fields.gutalin_dialogue_text_ids_phase0.as_slice(),
            fields.gutalin_dialogue_text_ids_phase1.as_slice(),
        ],
        speaker::HOSE => vec![
            fields.hose_dialogue_text_ids_phase0.as_slice(),
            fields.hose_dialogue_text_ids_phase1.as_slice(),
            fields.hose_dialogue_text_ids_phase2.as_slice(),
        ],
        speaker::BELOMOR => vec![
            fields.belomor_dialogue_text_ids_phase0.as_slice(),
            fields.belomor_dialogue_text_ids_phase1.as_slice(),
            fields.belomor_dialogue_text_ids_phase2.as_slice(),
            fields.belomor_dialogue_text_ids_phase3.as_slice(),
        ],
        speaker::KAINAZOVSKIY => vec![
            fields.kainazovskiy_dialogue_text_ids_phase0.as_slice(),
            fields.kainazovskiy_dialogue_text_ids_phase1.as_slice(),
            fields.kainazovskiy_dialogue_text_ids_phase2.as_slice(),
        ],
        speaker::COWARD => vec![fields.coward_dialogue_text_ids_phase0.as_slice()],
        speaker::WHISTLER => vec![fields.whistler_dialogue_text_ids_phase0.as_slice()],
        speaker::MANIKOVSKIY => vec![fields.manikovskiy_dialogue_text_ids_phase0.as_slice()],
        speaker::CAP => vec![fields.cap_dialogue_text_ids_phase0.as_slice()],
        speaker::KOBOLD => vec![
            fields.kobold_dialogue_text_ids_phase0.as_slice(),
            fields.kobold_dialogue_text_ids_phase1.as_slice(),
            fields.kobold_dialogue_text_ids_phase2.as_slice(),
        ],
        speaker::GHOST => vec![fields.ghost_dialogue_text_ids_phase0.as_slice()],
        speaker::RADIO => vec![
            fields.radio_dialogue_text_ids_phase0.as_slice(),
            fields.radio_dialogue_text_ids_phase1.as_slice(),
        ],
        _ => Vec::new(),
    }
}

/// Per-speaker choice-layout tables. Indexed directly by phase, so a phase past
/// the end throws in the original.
fn choice_layouts_by_phase(state: &GameState, speaker_id: i16) -> Vec<&[i8]> {
    match speaker_id {
        speaker::WONK => fields::wonk_dialogue_choice_layouts_by_phase(&state.fields),
        speaker::FENCE => fields::fence_dialogue_choice_layouts_by_phase(&state.fields),
        speaker::RUSTY => fields::rusty_dialogue_choice_layouts_by_phase(&state.fields),
        speaker::GALOSH => fields::galosh_dialogue_choice_layouts_by_phase(&state.fields),
        speaker::MOLE => fields::mole_dialogue_choice_layouts_by_phase(&state.fields),
        speaker::PARENT => fields::parent_dialogue_choice_layouts_by_phase(&state.fields),
        speaker::MUZZLE => fields::muzzle_dialogue_choice_layouts_by_phase(&state.fields),
        speaker::GUTALIN => fields::gutalin_dialogue_choice_layouts_by_phase(&state.fields),
        speaker::HOSE => fields::hose_dialogue_choice_layouts_by_phase(&state.fields),
        speaker::BELOMOR => fields::belomor_dialogue_choice_layouts_by_phase(&state.fields),
        speaker::KAINAZOVSKIY => {
            fields::kainazovskiy_dialogue_choice_layouts_by_phase(&state.fields)
        }
        speaker::COWARD => fields::coward_dialogue_choice_layouts_by_phase(&state.fields),
        speaker::WHISTLER => fields::whistler_dialogue_choice_layouts_by_phase(&state.fields),
        speaker::MANIKOVSKIY => fields::manikovskiy_dialogue_choice_layouts_by_phase(&state.fields),
        speaker::CAP => fields::cap_dialogue_choice_layouts_by_phase(&state.fields),
        speaker::KOBOLD => fields::kobold_dialogue_choice_layouts_by_phase(&state.fields),
        speaker::GHOST => fields::ghost_dialogue_choice_layouts_by_phase(&state.fields),
        speaker::RADIO => fields::radio_dialogue_choice_layouts_by_phase(&state.fields),
        _ => Vec::new(),
    }
}

/// How many phases a speaker's layouts-by-phase table holds.
///
/// The original indexes that table directly, so a phase at or past this count
/// throws rather than leaving the layout null.
pub fn choice_layout_count(state: &GameState, speaker_id: i16) -> usize {
    choice_layouts_by_phase(state, speaker_id).len()
}

/// The current phase for a speaker, from its persisted phase field.
pub fn phase_for_speaker(state: &GameState, speaker_id: i16) -> i8 {
    let fields = &state.fields;
    match speaker_id {
        speaker::WONK => fields.wonk_dialogue_phase,
        speaker::FENCE => fields.fence_dialogue_phase,
        speaker::RUSTY => fields.rusty_dialogue_phase,
        speaker::GALOSH => fields.galosh_dialogue_phase,
        speaker::MOLE => fields.mole_dialogue_phase,
        speaker::PARENT => fields.parent_dialogue_phase,
        speaker::MUZZLE => fields.muzzle_dialogue_phase,
        speaker::GUTALIN => fields.gutalin_dialogue_phase,
        speaker::HOSE => fields.hose_dialogue_phase,
        speaker::BELOMOR => fields.belomor_dialogue_phase,
        speaker::KAINAZOVSKIY => fields.kainazovskiy_dialogue_phase,
        speaker::COWARD => fields.coward_dialogue_phase,
        speaker::WHISTLER => fields.whistler_dialogue_phase,
        speaker::MANIKOVSKIY => fields.manikovskiy_dialogue_phase,
        speaker::CAP => fields.cap_dialogue_phase,
        speaker::KOBOLD => fields.kobold_dialogue_phase,
        speaker::GHOST => fields.ghost_dialogue_phase,
        speaker::RADIO => fields.radio_dialogue_phase,
        _ => 0,
    }
}

/// Sets a speaker's persisted phase -- the inverse of
/// [`phase_for_speaker`], for drivers that need to open a conversation at a
/// chosen point in its graph.
#[cfg(test)]
pub fn set_phase_for_speaker(state: &mut GameState, speaker_id: i16, phase: i8) {
    let fields = &mut state.fields;
    match speaker_id {
        speaker::WONK => fields.wonk_dialogue_phase = phase,
        speaker::FENCE => fields.fence_dialogue_phase = phase,
        speaker::RUSTY => fields.rusty_dialogue_phase = phase,
        speaker::GALOSH => fields.galosh_dialogue_phase = phase,
        speaker::MOLE => fields.mole_dialogue_phase = phase,
        speaker::PARENT => fields.parent_dialogue_phase = phase,
        speaker::MUZZLE => fields.muzzle_dialogue_phase = phase,
        speaker::GUTALIN => fields.gutalin_dialogue_phase = phase,
        speaker::HOSE => fields.hose_dialogue_phase = phase,
        speaker::BELOMOR => fields.belomor_dialogue_phase = phase,
        speaker::KAINAZOVSKIY => fields.kainazovskiy_dialogue_phase = phase,
        speaker::COWARD => fields.coward_dialogue_phase = phase,
        speaker::WHISTLER => fields.whistler_dialogue_phase = phase,
        speaker::MANIKOVSKIY => fields.manikovskiy_dialogue_phase = phase,
        speaker::CAP => fields.cap_dialogue_phase = phase,
        speaker::KOBOLD => fields.kobold_dialogue_phase = phase,
        speaker::GHOST => fields.ghost_dialogue_phase = phase,
        speaker::RADIO => fields.radio_dialogue_phase = phase,
        _ => {}
    }
}

/// `beginDialogue(short, byte)`.
///
/// Both `dialogueTextIds` and `dialogueChoiceLayout` are cleared to null first.
/// An unmatched speaker leaves them null. Known speakers index their phase
/// layout directly after the text switch, except HOSE phase -1, whose switch
/// arm returns before either the layout access or the common tail.
///
/// The original's tail runs only when the phase resolved a text table: the
/// two Hud calls -- `Hud.initializeDialogueTextCache()`,
/// `Hud.resetDialogueTitleScroll()` -- recorded as
/// [`GameplayInputEffect::BeginDialogueHud`], and then `setWorldMode(9)`,
/// performed **synchronously** here exactly as the bytecode does: the mode
/// must already read `DIALOGUE` when `GameState.update`'s tail checks it, or
/// a dialogue-opening frame with an open enemy damage window rolls an extra
/// `resolveHostileAttack` the original never makes (caught live by the
/// gameplay oracle's second radio broadcast). The residual liberty: a HUD
/// call failing at the deferred drain leaves the mode already switched,
/// where Java's throw would have aborted before `setWorldMode` -- a
/// fault-path-only difference, and the frame is abandoned either way.
pub fn begin_dialogue(
    state: &mut GameState,
    world: &mut World,
    effects: &mut Vec<GameplayInputEffect>,
    speaker_id: i16,
    entity_index: i8,
) {
    state.fields.dialogue_speaker_id = speaker_id;
    state.fields.dialogue_world_entity_index = entity_index;
    state.fields.dialogue_node_index = 0;
    state.fields.selected_dialogue_choice = 0;
    state.fields.dialogue_text_pair_index = 0;
    state.fields.dialogue_terminal_state = false;
    state.fields.dialogue_text_ids = None;
    state.fields.dialogue_choice_layout = None;
    // System.gc() -- a collection request has no Rust-observable game state.

    let phase = phase_for_speaker(state, speaker_id);
    if speaker_id == speaker::HOSE && phase == -1 {
        return;
    }
    let text_ids = text_ids_by_phase(state, speaker_id)
        .get(phase as usize)
        .map(|row| row.to_vec());
    state.fields.dialogue_text_ids = text_ids;

    let choice_layout = {
        let layouts = choice_layouts_by_phase(state, speaker_id);
        (!layouts.is_empty()).then(|| layouts[phase as usize].to_vec())
    };
    if choice_layout.is_some() {
        state.fields.dialogue_choice_layout = choice_layout;
    }

    if state.fields.dialogue_text_ids.is_some() {
        effects.push(GameplayInputEffect::BeginDialogueHud);
        world_mode::set_world_mode(world, WorldMode::Dialogue);
    }
}

/// `World.setWorldMode(World.previousWorldMode)` -- every dialogue exit.
fn return_to_previous_mode(world: &mut World) {
    let previous = world.previous_world_mode;
    world_mode::set_world_mode(world, previous);
}

/// `World.setDialogueTriggerCode(dialogueWorldEntityIndex, NONE)`.
fn clear_dialogue_entity_trigger(state: &GameState, world: &mut World) -> JavaResult<()> {
    world_updates::set_dialogue_trigger_code(
        world,
        state.fields.dialogue_world_entity_index,
        trigger_code::NONE,
    )
}

/// `openPickupScreen()` / `openMerchantScreen()`: load the inventory UI
/// images, show the inventory controller in the transfer or trade context,
/// and request a repaint. All three run on the host.
fn open_pickup_screen(effects: &mut Vec<GameplayInputEffect>) {
    effects.push(GameplayInputEffect::LoadInventoryUiImages);
    effects.push(GameplayInputEffect::OpenPickupScreen);
}

fn open_merchant_screen(effects: &mut Vec<GameplayInputEffect>) {
    effects.push(GameplayInputEffect::LoadInventoryUiImages);
    effects.push(GameplayInputEffect::OpenMerchantScreen);
}

/// `dispatchWorldEntityInteraction(byte)` -- FIRE on an interactive.
///
/// Routes the entity's trigger column: the three merchant tiers open the
/// trade screen with their stock table, speaker codes start a dialogue,
/// direct-grant codes (above 126, or exactly `MAP_UNLOCK`) go straight into
/// the inventory and clear the trigger, and the scripted 25..=58 band mixes
/// awards, pickups and map unlocks -- the searchable corpses are the pickup
/// arms.
pub fn dispatch_world_entity_interaction(
    state: &mut GameState,
    world: &mut World,
    hud: &mut HudTimingState,
    effects: &mut Vec<GameplayInputEffect>,
    entity_index: i8,
) -> stalker_jvm::JavaResult<()> {
    state.fields.interaction_world_entity_index = entity_index;
    let trigger = world_updates::get_dialogue_trigger_code(world, entity_index)?;

    if trigger == trigger_code::NONE || trigger <= trigger_code::SPEAKER_RANGE_LAST {
        if trigger == trigger_code::MERCHANT_BASIC {
            state.fields.merchant_item_ids = Some(vec![
                item_id::FIELD_FIRST_AID_KIT,
                item_id::ANTI_RADIATION_COMPLEX,
                item_id::AKS_74U_MAGAZINE,
                item_id::AK_47,
                item_id::LEATHER_JACKET,
                item_id::CHAIN_ARMOR_JACKET,
            ]);
            open_merchant_screen(effects);
            return Ok(());
        }
        if trigger == trigger_code::MERCHANT_STANDARD {
            state.fields.merchant_item_ids = Some(vec![
                item_id::FIELD_FIRST_AID_KIT,
                item_id::MILITARY_FIRST_AID_KIT,
                item_id::ANTI_RADIATION_COMPLEX,
                item_id::AKS_74U_MAGAZINE,
                item_id::AK_47,
                item_id::LEATHER_JACKET,
                item_id::CHAIN_ARMOR_JACKET,
                item_id::MERCENARY_OVERALLS,
                item_id::GROZA_OC_14,
                item_id::GROZA_OC_14_MAGAZINE,
            ]);
            open_merchant_screen(effects);
            return Ok(());
        } else if trigger == trigger_code::MERCHANT_FULL {
            state.fields.merchant_item_ids = Some(vec![
                item_id::FIELD_FIRST_AID_KIT,
                item_id::MILITARY_FIRST_AID_KIT,
                item_id::ANTI_RADIATION_COMPLEX,
                item_id::AKS_74U_MAGAZINE,
                item_id::AK_47,
                item_id::LEATHER_JACKET,
                item_id::CHAIN_ARMOR_JACKET,
                item_id::MERCENARY_OVERALLS,
                item_id::STALKER_OVERALLS,
                item_id::GROZA_OC_14,
                item_id::GROZA_OC_14_MAGAZINE,
                item_id::ENFIELD_L85S,
                item_id::ENFIELD_L85S_MAGAZINE,
            ]);
            open_merchant_screen(effects);
            return Ok(());
        } else {
            if trigger != trigger_code::NONE {
                begin_dialogue(state, world, effects, trigger, entity_index);
            }
            return Ok(());
        }
    }
    if trigger < trigger_code::UNLOCK_MAP_AND_PICKUP_131 || trigger > trigger_code::SCRIPTED_LAST {
        if trigger > trigger_code::DIRECT_ITEM_GRANT_ABOVE || trigger == item_id::MAP_UNLOCK {
            inventory::add_inventory_item(state, hud, world, trigger)?;
            world_updates::set_dialogue_trigger_code(world, entity_index, trigger_code::NONE)?;
            return Ok(());
        }
        if trigger == trigger_code::PICKUP_HOLLOW_AND_MAGAZINE {
            state.fields.pickup_item_ids = Some(vec![item_id::HOLLOW, item_id::AKS_74U_MAGAZINE]);
            open_pickup_screen(effects);
            return Ok(());
        } else if trigger != trigger_code::AWARD_QUEST_ITEMS_127_140 {
            state.fields.pickup_item_ids = Some(vec![trigger]);
            open_pickup_screen(effects);
            return Ok(());
        } else {
            inventory::add_inventory_item(state, hud, world, item_id::QUEST_ITEM_127)?;
            inventory::add_inventory_item(state, hud, world, item_id::MONEY_100)?;
            world_updates::set_dialogue_trigger_code(world, entity_index, trigger_code::NONE)?;
            return Ok(());
        }
    }
    if trigger == trigger_code::UNLOCK_MAP_AND_PICKUP_131 {
        state.fields.map_available = true;
        state.fields.pickup_item_ids = Some(vec![item_id::QUEST_ITEM_131]);
        open_pickup_screen(effects);
    }
    if trigger == trigger_code::AWARD_QUEST_ITEMS_140_128 {
        inventory::add_inventory_item(state, hud, world, item_id::MONEY_100)?;
        inventory::add_inventory_item(state, hud, world, item_id::QUEST_ITEM_128)?;
        world_updates::set_dialogue_trigger_code(world, entity_index, trigger_code::NONE)?;
    }
    if trigger == trigger_code::AWARD_127_AND_PICKUP_FLASH {
        inventory::add_inventory_item(state, hud, world, item_id::QUEST_ITEM_127)?;
        state.fields.pickup_item_ids = Some(vec![item_id::FLASH]);
        open_pickup_screen(effects);
    }
    if trigger == trigger_code::PICKUP_MILITARY_FIRST_AID_KIT {
        state.fields.pickup_item_ids = Some(vec![item_id::MILITARY_FIRST_AID_KIT]);
        open_pickup_screen(effects);
    }
    if trigger == trigger_code::PICKUP_GROZA_OC_14 {
        state.fields.pickup_item_ids = Some(vec![item_id::GROZA_OC_14]);
        open_pickup_screen(effects);
    }
    if trigger == trigger_code::PICKUP_FIELD_FIRST_AID_KIT {
        state.fields.pickup_item_ids = Some(vec![item_id::FIELD_FIRST_AID_KIT]);
        open_pickup_screen(effects);
    }
    if trigger == trigger_code::UNLOCK_MAP_AND_PICKUP_BATTERY {
        state.fields.map_available = true;
        state.fields.pickup_item_ids =
            Some(vec![item_id::BATTERY, item_id::MILITARY_FIRST_AID_KIT]);
        open_pickup_screen(effects);
    }
    if trigger == trigger_code::PICKUP_AK_47 {
        state.fields.pickup_item_ids = Some(vec![item_id::AK_47]);
        open_pickup_screen(effects);
    }
    if trigger == trigger_code::SCRIPTED_LAST {
        state.fields.map_available = true;
        world_updates::set_dialogue_trigger_code(world, entity_index, trigger_code::NONE)?;
    }
    Ok(())
}

/// `advanceDialogue()` -- one FIRE/right-soft press inside a conversation.
///
/// Eighteen per-speaker state machines over `dialogueNodeIndex`,
/// `selectedDialogueChoice` and the speaker's persisted phase. The outcomes
/// are where the campaign actually moves: map locations unlock, quest items
/// and money change hands, phases advance, and several arms end the
/// conversation by restoring the previous world mode. Transliterated arm for
/// arm; the phase/node/choice numerals are the recovered dialogue graph and
/// must not be "simplified".
pub fn advance_dialogue(
    state: &mut GameState,
    world: &mut World,
    hud: &mut HudTimingState,
    effects: &mut Vec<GameplayInputEffect>,
) -> stalker_jvm::JavaResult<()> {
    match state.fields.dialogue_speaker_id {
        speaker::WONK => {
            if state.fields.wonk_dialogue_phase == 0 {
                if state.fields.dialogue_node_index == 3 {
                    state.fields.dialogue_text_pair_index =
                        state.fields.dialogue_text_pair_index.wrapping_add(1);
                    state.fields.dialogue_terminal_state = true;
                } else {
                    let layouts = choice_layouts_by_phase(state, speaker::WONK);
                    let layout =
                        *java_array_ref(&layouts, state.fields.wonk_dialogue_phase as i32)?;
                    if *java_array_ref(layout, state.fields.dialogue_node_index as i32)? == 1 {
                        state.fields.dialogue_node_index =
                            state.fields.dialogue_node_index.wrapping_add(1);
                        state.fields.dialogue_text_pair_index =
                            state.fields.dialogue_text_pair_index.wrapping_add(1);
                    }
                }
            }
        }
        speaker::FENCE => {
            if state.fields.fence_dialogue_phase == 0 {
                let layouts = choice_layouts_by_phase(state, speaker::FENCE);
                let layout = *java_array_ref(&layouts, state.fields.fence_dialogue_phase as i32)?;
                if *java_array_ref(layout, state.fields.dialogue_node_index as i32)? == 1 {
                    state.fields.dialogue_node_index =
                        state.fields.dialogue_node_index.wrapping_add(1);
                    state.fields.dialogue_text_pair_index =
                        state.fields.dialogue_text_pair_index.wrapping_add(1);
                } else if state.fields.dialogue_node_index == 2 {
                    if state.fields.selected_dialogue_choice == 0 {
                        state.fields.dialogue_text_pair_index =
                            state.fields.dialogue_text_pair_index.wrapping_add(1);
                        state.fields.fence_dialogue_phase = 1;
                        state.fields.experience_points = state
                            .fields
                            .experience_points
                            .wrapping_add(quest_reward::FENCE_RADIO_DEAL_XP);
                        state.fields.dialogue_terminal_state = true;
                    } else if state.fields.selected_dialogue_choice == 1 {
                        return_to_previous_mode(world);
                    }
                }
            }
            if state.fields.fence_dialogue_phase == 1 {
                return_to_previous_mode(world);
            }
        }
        speaker::RUSTY => {
            if state.fields.rusty_dialogue_phase == 0 {
                let layouts = choice_layouts_by_phase(state, speaker::RUSTY);
                let layout = *java_array_ref(&layouts, state.fields.rusty_dialogue_phase as i32)?;
                if *java_array_ref(layout, state.fields.dialogue_node_index as i32)? == 1 {
                    state.fields.dialogue_node_index =
                        state.fields.dialogue_node_index.wrapping_add(1);
                    state.fields.dialogue_text_pair_index =
                        state.fields.dialogue_text_pair_index.wrapping_add(1);
                } else if state.fields.selected_dialogue_choice == 0 {
                    state.fields.rusty_dialogue_phase = 2;
                    state.fields.dialogue_node_index = 0;
                    state.fields.dialogue_text_pair_index =
                        state.fields.dialogue_text_pair_index.wrapping_add(1);
                    let location = state.map_location_order[0];
                    map_travel::unlock_map_location(state, world, location)?;
                    state.fields.dialogue_terminal_state = true;
                } else if state.fields.selected_dialogue_choice == 1 {
                    state.fields.dialogue_text_pair_index =
                        state.fields.dialogue_text_pair_index.wrapping_add(2);
                    state.fields.dialogue_terminal_state = true;
                } else if state.fields.selected_dialogue_choice == 2 {
                    state.fields.dialogue_text_pair_index =
                        state.fields.dialogue_text_pair_index.wrapping_add(3);
                    state.fields.rusty_dialogue_phase = 1;
                    state.fields.dialogue_terminal_state = true;
                }
            }
            if state.fields.rusty_dialogue_phase == 1 {
                if state.fields.dialogue_node_index != 0 {
                    if state.fields.dialogue_node_index == 1 {
                        if state.fields.selected_dialogue_choice != 0 {
                            if state.fields.selected_dialogue_choice == 1 {
                                state.fields.dialogue_text_pair_index =
                                    state.fields.dialogue_text_pair_index.wrapping_add(2);
                                state.fields.dialogue_terminal_state = true;
                            }
                            if state.fields.selected_dialogue_choice == 2 {
                                state.fields.dialogue_text_pair_index =
                                    state.fields.dialogue_text_pair_index.wrapping_add(3);
                                state.fields.rusty_dialogue_phase = 1;
                                state.fields.dialogue_terminal_state = true;
                            }
                        } else {
                            state.fields.rusty_dialogue_phase = 2;
                            state.fields.dialogue_text_pair_index =
                                state.fields.dialogue_text_pair_index.wrapping_add(1);
                            let location = state.map_location_order[0];
                            map_travel::unlock_map_location(state, world, location)?;
                            state.fields.dialogue_terminal_state = true;
                        }
                    }
                } else if state.fields.selected_dialogue_choice != 0 {
                    state.fields.dialogue_node_index = 0;
                    return_to_previous_mode(world);
                } else {
                    state.fields.dialogue_node_index =
                        state.fields.dialogue_node_index.wrapping_add(1);
                    state.fields.dialogue_text_pair_index =
                        state.fields.dialogue_text_pair_index.wrapping_add(1);
                }
            }
            if state.fields.rusty_dialogue_phase != 2 {
                if state.fields.rusty_dialogue_phase == 3 {
                    let layouts = choice_layouts_by_phase(state, speaker::RUSTY);
                    let layout =
                        *java_array_ref(&layouts, state.fields.rusty_dialogue_phase as i32)?;
                    if *java_array_ref(layout, state.fields.dialogue_node_index as i32)? != 1 {
                        if state.fields.dialogue_node_index == 2 {
                            if state.fields.selected_dialogue_choice == 0 {
                                state.fields.dialogue_node_index =
                                    state.fields.dialogue_node_index.wrapping_add(1);
                                state.fields.dialogue_text_pair_index =
                                    state.fields.dialogue_text_pair_index.wrapping_add(1);
                            } else if state.fields.selected_dialogue_choice == 1 {
                                state.fields.rusty_dialogue_phase = 6;
                                state.fields.dialogue_text_pair_index =
                                    state.fields.dialogue_text_pair_index.wrapping_add(4);
                                state.fields.dialogue_terminal_state = true;
                                inventory::add_inventory_item(state, hud, world, item_id::RADIO)?;
                            } else if state.fields.selected_dialogue_choice == 2 {
                                state.fields.dialogue_terminal_state = true;
                                state.fields.dialogue_text_pair_index =
                                    state.fields.dialogue_text_pair_index.wrapping_add(5);
                            }
                        }
                        if state.fields.dialogue_node_index == 3
                            && (state.fields.selected_dialogue_choice == 0
                                || state.fields.selected_dialogue_choice == 1)
                        {
                            state.fields.rusty_dialogue_phase = 4;
                            let location = state.map_location_order[1];
                            map_travel::unlock_map_location(state, world, location)?;
                            return_to_previous_mode(world);
                        }
                    } else {
                        state.fields.dialogue_node_index =
                            state.fields.dialogue_node_index.wrapping_add(1);
                        state.fields.dialogue_text_pair_index =
                            state.fields.dialogue_text_pair_index.wrapping_add(1);
                    }
                }
                if state.fields.rusty_dialogue_phase != 4 {
                    if state.fields.rusty_dialogue_phase == 5 {
                        if state.fields.dialogue_node_index == 0 {
                            if state.fields.selected_dialogue_choice == 0
                                && state.fields.gave_first_aid_to_whistler
                            {
                                state.fields.rusty_dialogue_phase = 6;
                                state.fields.dialogue_text_pair_index =
                                    state.fields.dialogue_text_pair_index.wrapping_add(1);
                                inventory::add_inventory_item(state, hud, world, item_id::RADIO)?;
                                state.fields.dialogue_terminal_state = true;
                            } else if state.fields.selected_dialogue_choice == 1
                                && !state.fields.gave_first_aid_to_whistler
                            {
                                state.fields.dialogue_node_index =
                                    state.fields.dialogue_node_index.wrapping_add(2);
                                state.fields.dialogue_text_pair_index =
                                    state.fields.dialogue_text_pair_index.wrapping_add(2);
                            }
                        }
                        if state.fields.dialogue_node_index == 2 {
                            if state.fields.selected_dialogue_choice == 0
                                && inventory::has_inventory_item_short(state, item_id::MOONLIGHT)
                            {
                                state.fields.rusty_dialogue_phase = 6;
                                if inventory::is_item_equipped(state, item_id::MOONLIGHT) {
                                    inventory::deactivate_inventory_item(
                                        state,
                                        hud,
                                        world,
                                        item_id::MOONLIGHT,
                                    )?;
                                }
                                inventory::remove_inventory_item(state, item_id::MOONLIGHT);
                                inventory::add_inventory_item(state, hud, world, item_id::RADIO)?;
                                state.fields.dialogue_terminal_state = true;
                                state.fields.dialogue_text_pair_index =
                                    state.fields.dialogue_text_pair_index.wrapping_add(1);
                            } else if state.fields.selected_dialogue_choice == 1 {
                                state.fields.rusty_dialogue_phase = 6;
                                inventory::add_inventory_item(state, hud, world, item_id::RADIO)?;
                                state.fields.dialogue_text_pair_index =
                                    state.fields.dialogue_text_pair_index.wrapping_add(2);
                                state.fields.dialogue_terminal_state = true;
                            }
                        }
                    }
                    if state.fields.rusty_dialogue_phase == 6 {
                        return_to_previous_mode(world);
                    }
                } else {
                    return_to_previous_mode(world);
                }
            } else {
                return_to_previous_mode(world);
            }
        }
        speaker::GALOSH => {
            if state.fields.galosh_dialogue_phase == 0 {
                if state.fields.selected_dialogue_choice == 4 {
                    return_to_previous_mode(world);
                } else {
                    state.fields.dialogue_text_pair_index = state
                        .fields
                        .dialogue_text_pair_index
                        .wrapping_add(state.fields.selected_dialogue_choice)
                        .wrapping_add(1);
                    state.fields.dialogue_terminal_state = true;
                    if state.fields.selected_dialogue_choice == 3 {
                        let location = state.map_location_order[2];
                        map_travel::unlock_map_location(state, world, location)?;
                    }
                }
            }
            if state.fields.galosh_dialogue_phase == 1 && state.fields.selected_dialogue_choice == 0
            {
                state.fields.dialogue_terminal_state = true;
                state.fields.dialogue_text_pair_index =
                    state.fields.dialogue_text_pair_index.wrapping_add(1);
            }
        }
        speaker::MOLE => {
            if state.fields.mole_dialogue_phase == 0 {
                if state.fields.dialogue_node_index != 0 {
                    if state.fields.dialogue_node_index == 1 {
                        if state.fields.selected_dialogue_choice == 0 {
                            state.fields.dialogue_text_pair_index =
                                state.fields.dialogue_text_pair_index.wrapping_add(1);
                            state.fields.money_balance =
                                state.fields.money_balance.wrapping_sub(50);
                            state.fields.dialogue_terminal_state = true;
                        } else if state.fields.selected_dialogue_choice == 1 {
                            state.fields.dialogue_text_pair_index =
                                state.fields.dialogue_text_pair_index.wrapping_add(2);
                            state.fields.money_balance =
                                state.fields.money_balance.wrapping_sub(50);
                            state.fields.dialogue_terminal_state = true;
                        } else if state.fields.selected_dialogue_choice == 2 {
                            state.fields.dialogue_text_pair_index =
                                state.fields.dialogue_text_pair_index.wrapping_add(3);
                            state.fields.money_balance =
                                state.fields.money_balance.wrapping_sub(50);
                            state.fields.dialogue_terminal_state = true;
                        } else if state.fields.selected_dialogue_choice == 3 {
                            return_to_previous_mode(world);
                        }
                    }
                } else if state.fields.selected_dialogue_choice == 0 {
                    state.fields.dialogue_text_pair_index =
                        state.fields.dialogue_text_pair_index.wrapping_add(1);
                    state.fields.dialogue_node_index =
                        state.fields.dialogue_node_index.wrapping_add(1);
                } else if state.fields.selected_dialogue_choice == 1 {
                    state.fields.dialogue_text_pair_index =
                        state.fields.dialogue_text_pair_index.wrapping_add(6);
                    state.fields.dialogue_terminal_state = true;
                } else if state.fields.selected_dialogue_choice == 2 {
                    return_to_previous_mode(world);
                }
            }
        }
        speaker::PARENT => {
            if state.fields.parent_dialogue_phase == 0 {
                if state.fields.dialogue_node_index == 0 || state.fields.dialogue_node_index == 1 {
                    state.fields.dialogue_text_pair_index =
                        state.fields.dialogue_text_pair_index.wrapping_add(1);
                    state.fields.dialogue_node_index =
                        state.fields.dialogue_node_index.wrapping_add(1);
                } else if state.fields.dialogue_node_index == 2 {
                    if state.fields.selected_dialogue_choice == 0 {
                        state.fields.dialogue_text_pair_index =
                            state.fields.dialogue_text_pair_index.wrapping_add(1);
                        state.fields.dialogue_terminal_state = true;
                        state.fields.parent_dialogue_phase = 1;
                        let location = state.map_location_order[6];
                        map_travel::unlock_map_location(state, world, location)?;
                    } else if state.fields.selected_dialogue_choice != 1 {
                        if state.fields.selected_dialogue_choice == 2 {
                            state.fields.dialogue_text_pair_index =
                                state.fields.dialogue_text_pair_index.wrapping_add(3);
                            state.fields.dialogue_terminal_state = true;
                        }
                    } else if state.fields.money_balance >= 500 {
                        state.fields.dialogue_text_pair_index =
                            state.fields.dialogue_text_pair_index.wrapping_add(2);
                        state.fields.dialogue_terminal_state = true;
                        state.fields.money_balance = state.fields.money_balance.wrapping_sub(500);
                        map_travel::unlock_map_location(state, world, 9)?;
                        state.fields.parent_dialogue_phase = 3;
                    }
                }
            }
            if state.fields.parent_dialogue_phase == 1 {
                if state.fields.selected_dialogue_choice != 0 {
                    if state.fields.selected_dialogue_choice == 1 {
                        return_to_previous_mode(world);
                    }
                } else if state.fields.money_balance >= 500 {
                    state.fields.dialogue_text_pair_index =
                        state.fields.dialogue_text_pair_index.wrapping_add(1);
                    state.fields.dialogue_terminal_state = true;
                    state.fields.money_balance = state.fields.money_balance.wrapping_sub(500);
                    map_travel::unlock_map_location(state, world, 9)?;
                    let closed = state.map_location_order[6];
                    *java_array_mut(&mut world.location_closed, closed as i32)? = true;
                    state.fields.parent_dialogue_phase = 3;
                }
            }
            if state.fields.parent_dialogue_phase == 2 {
                if state.fields.selected_dialogue_choice != 0 {
                    if state.fields.selected_dialogue_choice != 1 {
                        if state.fields.selected_dialogue_choice == 2 {
                            return_to_previous_mode(world);
                        }
                    } else if state.fields.money_balance >= 500 {
                        state.fields.dialogue_text_pair_index =
                            state.fields.dialogue_text_pair_index.wrapping_add(2);
                        state.fields.dialogue_terminal_state = true;
                        state.fields.money_balance = state.fields.money_balance.wrapping_sub(500);
                        map_travel::unlock_map_location(state, world, 9)?;
                        state.fields.parent_dialogue_phase = 3;
                    }
                } else if inventory::has_inventory_item_short(state, item_id::BATTERY) {
                    state.fields.dialogue_text_pair_index =
                        state.fields.dialogue_text_pair_index.wrapping_add(1);
                    state.fields.dialogue_terminal_state = true;
                    if inventory::is_item_equipped(state, item_id::BATTERY) {
                        inventory::deactivate_inventory_item(state, hud, world, item_id::BATTERY)?;
                    }
                    inventory::remove_inventory_item(state, item_id::BATTERY);
                    map_travel::unlock_map_location(state, world, 9)?;
                    state.fields.parent_dialogue_phase = 3;
                }
            }
            if state.fields.parent_dialogue_phase == 3 {
                return_to_previous_mode(world);
            } else if state.fields.parent_dialogue_phase == 4 {
                if state.fields.dialogue_node_index != 1 {
                    state.fields.dialogue_text_pair_index =
                        state.fields.dialogue_text_pair_index.wrapping_add(1);
                    state.fields.dialogue_node_index =
                        state.fields.dialogue_node_index.wrapping_add(1);
                } else {
                    let location = state.map_location_order[8];
                    map_travel::unlock_map_location(state, world, location)?;
                    clear_dialogue_entity_trigger(state, world)?;
                    return_to_previous_mode(world);
                }
            }
        }
        speaker::MUZZLE => {
            if state.fields.muzzle_dialogue_phase == 0 {
                if state.fields.selected_dialogue_choice == 0 {
                    state.fields.dialogue_text_pair_index =
                        state.fields.dialogue_text_pair_index.wrapping_add(1);
                    state.fields.dialogue_terminal_state = true;
                    state.fields.muzzle_dialogue_phase = 1;
                    let location = state.map_location_order[5];
                    map_travel::unlock_map_location(state, world, location)?;
                } else if state.fields.selected_dialogue_choice == 1 {
                    state.fields.dialogue_text_pair_index =
                        state.fields.dialogue_text_pair_index.wrapping_add(2);
                    state.fields.dialogue_terminal_state = true;
                } else if state.fields.selected_dialogue_choice == 2 {
                    return_to_previous_mode(world);
                }
            }
            if state.fields.muzzle_dialogue_phase == 1 {
                state.fields.dialogue_text_pair_index =
                    state.fields.dialogue_text_pair_index.wrapping_add(1);
                state.fields.dialogue_terminal_state = true;
            } else if state.fields.muzzle_dialogue_phase == 2 {
                state.fields.muzzle_dialogue_phase = 3;
                inventory::add_inventory_item(state, hud, world, item_id::MERCENARY_OVERALLS)?;
                return_to_previous_mode(world);
            } else if state.fields.muzzle_dialogue_phase == 3 {
                return_to_previous_mode(world);
            }
        }
        speaker::GUTALIN => {
            if state.fields.gutalin_dialogue_phase == 0 {
                if state.fields.selected_dialogue_choice == 0 {
                    if state.fields.money_balance >= 600 {
                        state.fields.dialogue_text_pair_index =
                            state.fields.dialogue_text_pair_index.wrapping_add(1);
                        state.fields.money_balance = state.fields.money_balance.wrapping_sub(600);
                        state.fields.player_level = state.fields.player_level.wrapping_add(1);
                        state.fields.gutalin_dialogue_phase = 1;
                        state.fields.dialogue_terminal_state = true;
                    }
                } else if state.fields.selected_dialogue_choice == 1 {
                    state.fields.dialogue_text_pair_index =
                        state.fields.dialogue_text_pair_index.wrapping_add(2);
                    state.fields.dialogue_terminal_state = true;
                }
            }
            if state.fields.gutalin_dialogue_phase == 1 {
                return_to_previous_mode(world);
            }
        }
        speaker::HOSE => {
            if state.fields.hose_dialogue_phase == 0 {
                if state.fields.dialogue_node_index == 0 {
                    state.fields.dialogue_node_index =
                        state.fields.dialogue_node_index.wrapping_add(1);
                    state.fields.dialogue_text_pair_index =
                        state.fields.dialogue_text_pair_index.wrapping_add(1);
                } else if state.fields.selected_dialogue_choice == 0 {
                    state.fields.dialogue_text_pair_index =
                        state.fields.dialogue_text_pair_index.wrapping_add(1);
                    state.fields.hose_dialogue_phase = 1;
                    let location = state.map_location_order[11];
                    map_travel::unlock_map_location(state, world, location)?;
                    state.fields.dialogue_terminal_state = true;
                } else if state.fields.selected_dialogue_choice == 1 {
                    state.fields.dialogue_text_pair_index =
                        state.fields.dialogue_text_pair_index.wrapping_add(2);
                    state.fields.dialogue_terminal_state = true;
                }
            }
            if state.fields.hose_dialogue_phase == 1 {
                return_to_previous_mode(world);
            } else if state.fields.hose_dialogue_phase == 2 {
                state.fields.dialogue_text_pair_index =
                    state.fields.dialogue_text_pair_index.wrapping_add(1);
                state.fields.dialogue_terminal_state = true;
                state.fields.money_balance = state
                    .fields
                    .money_balance
                    .wrapping_add(quest_reward::HOSE_CD_DELIVERY_MONEY);
                clear_dialogue_entity_trigger(state, world)?;
                state.fields.hose_dialogue_phase = -1;
            }
        }
        speaker::BELOMOR => {
            if state.fields.belomor_dialogue_phase == 0 {
                if state.fields.dialogue_node_index < 3 {
                    state.fields.dialogue_node_index =
                        state.fields.dialogue_node_index.wrapping_add(1);
                    state.fields.dialogue_text_pair_index =
                        state.fields.dialogue_text_pair_index.wrapping_add(1);
                } else if state.fields.selected_dialogue_choice == 0 {
                    let location = state.map_location_order[10];
                    map_travel::unlock_map_location(state, world, location)?;
                    state.fields.belomor_dialogue_phase = 1;
                    return_to_previous_mode(world);
                } else if state.fields.selected_dialogue_choice == 1 {
                    return_to_previous_mode(world);
                }
            }
            if state.fields.belomor_dialogue_phase == 1 || state.fields.belomor_dialogue_phase == 3
            {
                return_to_previous_mode(world);
            } else if state.fields.belomor_dialogue_phase == 2 {
                if state.fields.dialogue_node_index != 1 {
                    state.fields.dialogue_node_index =
                        state.fields.dialogue_node_index.wrapping_add(1);
                    state.fields.dialogue_text_pair_index =
                        state.fields.dialogue_text_pair_index.wrapping_add(1);
                } else {
                    state.fields.belomor_dialogue_phase = 3;
                    return_to_previous_mode(world);
                }
            }
        }
        speaker::KAINAZOVSKIY => {
            if state.fields.kainazovskiy_dialogue_phase != 0 {
                if state.fields.kainazovskiy_dialogue_phase == 1 {
                    if state.fields.dialogue_node_index == 1 {
                        return_to_previous_mode(world);
                        let location = state.map_location_order[12];
                        map_travel::unlock_map_location(state, world, location)?;
                        state.fields.kainazovskiy_dialogue_phase = 1;
                    } else {
                        state.fields.dialogue_node_index =
                            state.fields.dialogue_node_index.wrapping_add(1);
                        state.fields.dialogue_text_pair_index =
                            state.fields.dialogue_text_pair_index.wrapping_add(1);
                    }
                }
                if state.fields.kainazovskiy_dialogue_phase == 2 {
                    return_to_previous_mode(world);
                    clear_dialogue_entity_trigger(state, world)?;
                    state.fields.kobold_dialogue_phase = 2;
                    inventory::add_inventory_item(state, hud, world, item_id::QUEST_ITEM_128)?;
                }
            } else if state.fields.dialogue_node_index != 1 {
                if state.fields.dialogue_node_index != 6 {
                    state.fields.dialogue_node_index =
                        state.fields.dialogue_node_index.wrapping_add(1);
                    state.fields.dialogue_text_pair_index =
                        state.fields.dialogue_text_pair_index.wrapping_add(1);
                } else {
                    return_to_previous_mode(world);
                    let location = state.map_location_order[12];
                    map_travel::unlock_map_location(state, world, location)?;
                    state.fields.kainazovskiy_dialogue_phase = 1;
                }
            } else if state.fields.selected_dialogue_choice != 0
                || state.fields.chose_to_kill_manikovskiy
            {
                state.fields.dialogue_node_index = state.fields.dialogue_node_index.wrapping_add(3);
                state.fields.dialogue_text_pair_index =
                    state.fields.dialogue_text_pair_index.wrapping_add(2);
            }
        }
        speaker::COWARD => {
            if state.fields.coward_dialogue_phase == 0 {
                if state.fields.dialogue_node_index == 0 {
                    state.fields.dialogue_text_pair_index =
                        state.fields.dialogue_text_pair_index.wrapping_add(1);
                    state.fields.dialogue_node_index =
                        state.fields.dialogue_node_index.wrapping_add(1);
                } else if state.fields.dialogue_node_index == 1 {
                    let location = state.map_location_order[4];
                    map_travel::unlock_map_location(state, world, location)?;
                    clear_dialogue_entity_trigger(state, world)?;
                    return_to_previous_mode(world);
                }
            }
        }
        speaker::WHISTLER => {
            if state.fields.whistler_dialogue_phase == 0 {
                if state.fields.dialogue_node_index == 0 {
                    state.fields.dialogue_node_index =
                        state.fields.dialogue_node_index.wrapping_add(1);
                    state.fields.dialogue_text_pair_index =
                        state.fields.dialogue_text_pair_index.wrapping_add(1);
                } else if state.fields.dialogue_node_index == 1 {
                    if state.fields.selected_dialogue_choice == 0
                        && (inventory::has_inventory_item_short(
                            state,
                            item_id::FIELD_FIRST_AID_KIT,
                        ) || inventory::has_inventory_item_short(
                            state,
                            item_id::MILITARY_FIRST_AID_KIT,
                        ))
                    {
                        state.fields.dialogue_text_pair_index =
                            state.fields.dialogue_text_pair_index.wrapping_add(1);
                        state.fields.dialogue_terminal_state = true;
                        state.fields.gave_first_aid_to_whistler = true;
                        if inventory::has_inventory_item_short(state, item_id::FIELD_FIRST_AID_KIT)
                        {
                            inventory::remove_inventory_item(state, item_id::FIELD_FIRST_AID_KIT);
                        } else if inventory::has_inventory_item_short(
                            state,
                            item_id::MILITARY_FIRST_AID_KIT,
                        ) {
                            inventory::remove_inventory_item(
                                state,
                                item_id::MILITARY_FIRST_AID_KIT,
                            );
                        }
                        clear_dialogue_entity_trigger(state, world)?;
                        state.fields.map_available = true;
                    } else if state.fields.selected_dialogue_choice == 1 {
                        state.fields.dialogue_text_pair_index =
                            state.fields.dialogue_text_pair_index.wrapping_add(2);
                        state.fields.dialogue_terminal_state = true;
                        // `(short) 141` in the original -- `ItemId.MONEY_250`.
                        inventory::add_inventory_item(state, hud, world, item_id::MONEY_250)?;
                        inventory::add_inventory_item(state, hud, world, item_id::MOONLIGHT)?;
                        clear_dialogue_entity_trigger(state, world)?;
                        state.fields.map_available = true;
                    }
                }
            }
        }
        speaker::MANIKOVSKIY => {
            clear_dialogue_entity_trigger(state, world)?;
            if state.fields.selected_dialogue_choice != 0 {
                state.fields.dialogue_text_pair_index =
                    state.fields.dialogue_text_pair_index.wrapping_add(2);
                let location = state.map_location_order[8];
                map_travel::unlock_map_location(state, world, location)?;
                state.fields.experience_points = state
                    .fields
                    .experience_points
                    .wrapping_add(quest_reward::MANIKOVSKIY_ASSIGNMENT_XP);
                state.fields.dialogue_terminal_state = true;
            } else {
                state.fields.chose_to_kill_manikovskiy = true;
                inventory::add_inventory_item(state, hud, world, item_id::RADIO)?;
                return_to_previous_mode(world);
            }
        }
        speaker::CAP => {
            if state.fields.dialogue_node_index == 2 {
                let location = state.map_location_order[7];
                map_travel::unlock_map_location(state, world, location)?;
                clear_dialogue_entity_trigger(state, world)?;
                return_to_previous_mode(world);
            }
            state.fields.dialogue_text_pair_index =
                state.fields.dialogue_text_pair_index.wrapping_add(1);
            state.fields.dialogue_node_index = state.fields.dialogue_node_index.wrapping_add(1);
        }
        speaker::KOBOLD => {
            if state.fields.kobold_dialogue_phase == 0 {
                if state.fields.dialogue_node_index == 1 {
                    clear_dialogue_entity_trigger(state, world)?;
                    return_to_previous_mode(world);
                    inventory::add_inventory_item(state, hud, world, item_id::QUEST_ITEM_127)?;
                    state.fields.kainazovskiy_dialogue_phase = 2;
                } else {
                    state.fields.dialogue_node_index =
                        state.fields.dialogue_node_index.wrapping_add(1);
                    state.fields.dialogue_text_pair_index =
                        state.fields.dialogue_text_pair_index.wrapping_add(1);
                }
            }
            if state.fields.kobold_dialogue_phase == 1 {
                if state.fields.dialogue_node_index == 3 {
                    state.fields.kobold_dialogue_phase = 0;
                    world.map_travel_origin_sublevel_id = world.current_sublevel_id;
                    world.current_location_id = 16;
                    let current = world.current_location_id as i32;
                    let repeatable = world.current_location_id == 1
                        || world.current_location_id == 6
                        || world.current_location_id == 12;
                    *java_array_mut(&mut world.location_repeatable, current)? = repeatable;
                    let repeatable = *java_array_ref(&world.location_repeatable, current)?;
                    *java_array_mut(&mut world.location_closed, current)? = !repeatable;
                    world_mode::set_world_mode(world, WorldMode::LoadRequested);
                    clear_dialogue_entity_trigger(state, world)?;
                } else {
                    state.fields.dialogue_node_index =
                        state.fields.dialogue_node_index.wrapping_add(1);
                    state.fields.dialogue_text_pair_index =
                        state.fields.dialogue_text_pair_index.wrapping_add(1);
                }
            }
            if state.fields.kobold_dialogue_phase == 2 {
                world_mode::set_world_mode(world, WorldMode::Playing);
                clear_dialogue_entity_trigger(state, world)?;
                state.fields.ending_cutscene_active = true;
            }
        }
        speaker::GHOST => {
            if state.fields.dialogue_node_index != 4 {
                state.fields.dialogue_text_pair_index =
                    state.fields.dialogue_text_pair_index.wrapping_add(1);
                state.fields.dialogue_node_index = state.fields.dialogue_node_index.wrapping_add(1);
            } else {
                effects.push(GameplayInputEffect::ResetPlayerCount);
                world_mode::set_timed_world_mode(world, WorldMode::Ending, 5000);
            }
        }
        speaker::RADIO => {
            if state.fields.radio_dialogue_phase == 0 {
                state.fields.dialogue_terminal_state = true;
                let location = state.map_location_order[3];
                map_travel::unlock_map_location(state, world, location)?;
                state.fields.dialogue_text_pair_index =
                    state.fields.dialogue_text_pair_index.wrapping_add(1);
                state.fields.radio_available = false;
                state.fields.radio_dialogue_phase = 1;
            } else if state.fields.radio_dialogue_phase == 1 {
                if state.fields.dialogue_node_index != 1 {
                    state.fields.dialogue_node_index =
                        state.fields.dialogue_node_index.wrapping_add(1);
                    state.fields.dialogue_text_pair_index =
                        state.fields.dialogue_text_pair_index.wrapping_add(1);
                } else {
                    state.fields.dialogue_terminal_state = true;
                    let location = state.map_location_order[9];
                    map_travel::unlock_map_location(state, world, location)?;
                    state.fields.dialogue_text_pair_index =
                        state.fields.dialogue_text_pair_index.wrapping_add(1);
                    state.fields.radio_available = false;
                }
            }
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_speaker_in_range_selects_its_phase_zero_tables() {
        for speaker_id in speaker::FIRST..=speaker::LAST {
            let mut state = GameState::new();
            begin_dialogue(
                &mut state,
                &mut World::default(),
                &mut Vec::new(),
                speaker_id,
                0,
            );
            assert!(
                state.fields.dialogue_text_ids.is_some(),
                "speaker {speaker_id} must have phase-0 text"
            );
            assert!(
                state.fields.dialogue_choice_layout.is_some(),
                "speaker {speaker_id} must have a phase-0 layout"
            );
            assert_eq!(state.fields.dialogue_speaker_id, speaker_id);
            assert_eq!(state.fields.dialogue_node_index, 0);
            assert!(!state.fields.dialogue_terminal_state);
        }
    }

    #[test]
    fn rusty_has_seven_phases_and_wonk_one() {
        let state = GameState::new();
        assert_eq!(text_ids_by_phase(&state, speaker::RUSTY).len(), 7);
        assert_eq!(text_ids_by_phase(&state, speaker::WONK).len(), 1);
    }

    #[test]
    fn an_unknown_speaker_leaves_both_tables_null() {
        let mut state = GameState::new();
        begin_dialogue(&mut state, &mut World::default(), &mut Vec::new(), 99, 0);
        assert!(state.fields.dialogue_text_ids.is_none());
        assert!(state.fields.dialogue_choice_layout.is_none());
    }

    /// Kobold starts at phase 1, not 0, so a fresh game begins its
    /// conversation one step in.
    #[test]
    fn kobold_begins_at_phase_one() {
        let mut state = GameState::new();
        crate::inventory::reset_dialogue_phases(&mut state);
        assert_eq!(phase_for_speaker(&state, speaker::KOBOLD), 1);
        begin_dialogue(
            &mut state,
            &mut World::default(),
            &mut Vec::new(),
            speaker::KOBOLD,
            0,
        );
        assert_eq!(
            state.fields.dialogue_text_ids,
            Some(fields::kobold_dialogue_text_ids_phase1())
        );
    }

    /// Every speaker at every phase can be walked to an exit without the
    /// text-pair cursor running off its own text table.
    ///
    /// `Hud.drawDialogueTitle` indexes `dialogueTextLines[dialogueTextPairIndex]`
    /// and `initializeDialogueTextCache` sizes that array from
    /// `dialogueTextIds`, so a cursor past the table is not a cosmetic
    /// overshoot -- it is an out-of-bounds index on the very next frame, which
    /// reaches the player as the game freezing mid-conversation. This sweeps
    /// the whole recovered graph rather than the one speaker a bug report
    /// happened to name.
    #[test]
    fn no_speaker_walks_its_text_cursor_off_the_table() {
        for speaker_id in speaker::FIRST..=speaker::LAST {
            let state = GameState::new();
            let phases = choice_layout_count(&state, speaker_id);
            for phase in 0..phases as i8 {
                let mut state = GameState::new();
                let mut world = World::default();
                let mut hud = HudTimingState::default();
                let mut effects = Vec::new();
                set_phase_for_speaker(&mut state, speaker_id, phase);
                begin_dialogue(&mut state, &mut world, &mut effects, speaker_id, 0);
                let Some(texts) = state.fields.dialogue_text_ids.clone() else {
                    continue;
                };
                // Sweep every choice the player could hold down, since the
                // arms branch on `selectedDialogueChoice`.
                for choice in 0..5i8 {
                    let mut state = state.clone();
                    let mut world = world.clone();
                    state.fields.selected_dialogue_choice = choice;
                    for step in 0..24 {
                        if state.fields.dialogue_terminal_state
                            || world.world_mode != WorldMode::Dialogue
                        {
                            break;
                        }
                        advance_dialogue(&mut state, &mut world, &mut hud, &mut effects).unwrap();
                        // Only a frame that still *draws* indexes the cache.
                        // Several arms -- CAP's is the clearest -- leave the
                        // conversation and then increment the cursor anyway;
                        // that overshoot is the original's and is never read.
                        if world.world_mode != WorldMode::Dialogue {
                            break;
                        }
                        // `drawDialogueTitle` indexes `textLines[pair * 2]`,
                        // so the pair cursor is bounded by half the table.
                        let title_slot = state.fields.dialogue_text_pair_index as usize * 2;
                        assert!(
                            title_slot < texts.len(),
                            "speaker {speaker_id} phase {phase} choice {choice} step {step}: \
                             title slot {title_slot} ran past its {}-entry table",
                            texts.len(),
                        );
                    }
                }
            }
        }
    }
}
