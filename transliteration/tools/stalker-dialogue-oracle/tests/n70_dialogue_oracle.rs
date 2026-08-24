//! Per-branch differential verification of the N70 dialogue pack.
//!
//! Reference: the strict transliteration (`stalker-game-xlat`), driven
//! through `beginDialogue`/`advanceDialogue` and a faithful mirror of
//! `GameState.handleDialogueInput`'s navigation and fire handling. The
//! transliteration itself is held equal to the original bytecode by the
//! `dialogue-advance` and `dialogue-render` scenarios of
//! `just port-oracle-check`, so agreement here closes the chain
//! bytecode -> named Java -> transliteration -> DSL + modern engine.
//!
//! Candidate: the LIVE production path. Content comes from
//! `ContentDatabase::import_jar` (which installs the DSL pack), seeds go
//! through the real save/restore path, and every step runs
//! `GameSession::advance` with a `DialogueChoice` command followed by
//! `dialogue_view`/`close_finished_dialogue` - never a bespoke interpreter.
//!
//! The walker enumerates every choice sequence of every phase of every
//! dialogue under every reviewed seed variant, comparing the offered
//! speech/choice text slots at each step and the complete campaign state
//! (money, experience, level, items, flags, phases, locations, triggers,
//! travel, ending) after every conversation-closing branch. Inert gated
//! choices are taken once each and must leave both sides unchanged.

use serde::Deserialize;
use stalker_content::{ContentDatabase, DialogueId, EntityId, N70_DIALOGUE_LEDGER};
use stalker_engine::{DialogueView, GameConfig, GameSession, GameSnapshot, InputCommand, SaveGame};
use stalker_game_xlat::{
    dialogue as xdialogue,
    game_state::GameState,
    gameplay_input::GameplayInputEffect,
    hud::HudTimingState,
    inventory, level_limits,
    world_mode::{self, WorldMode},
    world_state::World,
    world_updates,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::PathBuf,
    sync::{Arc, OnceLock},
};

/// (dialogue ID, DialogueSpeaker constant, new-game persisted phase).
const SPEAKERS: [(&str, i16, i32); 18] = [
    ("wonk", 4, 0),
    ("fence", 5, 0),
    ("rusty", 6, 0),
    ("galosh", 7, 0),
    ("mole", 8, 0),
    ("parent", 9, 0),
    ("muzzle", 10, 0),
    ("gutalin", 11, 0),
    ("hose", 12, 0),
    ("belomor", 13, 0),
    ("kainazovskiy", 14, 0),
    ("coward", 15, 0),
    ("whistler", 16, 0),
    ("manikovskiy", 17, 0),
    ("cap", 18, 0),
    ("kobold", 19, 1),
    ("ghost", 20, 0),
    ("radio", 21, 0),
];

/// Raw `MapLocation` IDs to the stable names the DSL uses. Raw 9 and 16
/// have no recovered mission names.
const LOCATIONS: [(usize, &str); 15] = [
    (2, "find-artifact-bandits-base"),
    (3, "kill-bandits-forest-road"),
    (4, "find-stalker-in-sewerage"),
    (5, "find-commander-bandits-den"),
    (6, "go-to-stalkers-camp"),
    (7, "find-battery"),
    (8, "cope-with-bandits"),
    (9, "location-9"),
    (10, "liquidate-scientist-manikovskiy"),
    (11, "arrive-to-exit-point"),
    (12, "find-scientist-assistant-kainazovskiy"),
    (13, "cope-belomor-friends"),
    (14, "find-cd-in-sewerage"),
    (15, "go-to-shelter-second"),
    (16, "location-16"),
];

/// Raw item IDs the dialogues move, with their stable names. The Fort-12
/// pistol is the new-game baseline occupying inventory slot 0, which the
/// original `removeInventoryItem` never scans; both sides carry it so the
/// reference removals behave as they do in real play.
const ITEMS: [(i16, &str); 8] = [
    (101, "field-first-aid-kit"),
    (102, "military-first-aid-kit"),
    (112, "mercenary-overalls"),
    (116, "fort-12-pistol"),
    (124, "moonlight"),
    (125, "battery"),
    (127, "quest-item-127"),
    (128, "quest-item-128"),
];

const KNOWN_FLAGS: [&str; 5] = [
    "gave-first-aid-to-whistler",
    "chose-to-kill-manikovskiy",
    "radio-available",
    "map-available",
    "ending-cutscene-active",
];

#[derive(Clone, Default)]
struct Seed {
    money: i32,
    items: &'static [i16],
    gave_first_aid: bool,
    chose_to_kill: bool,
    radio_available: bool,
}

struct Scenario {
    dialogue: &'static str,
    phase: i32,
    label: &'static str,
    seed: Seed,
}

fn scenario(dialogue: &'static str, phase: i32, label: &'static str, seed: Seed) -> Scenario {
    Scenario {
        dialogue,
        phase,
        label,
        seed,
    }
}

fn scenarios() -> Vec<Scenario> {
    let mut list = Vec::new();
    let plain = |dialogue, phase| scenario(dialogue, phase, "default", Seed::default());
    list.push(plain("wonk", 0));
    list.push(plain("fence", 0));
    list.push(plain("fence", 1));
    for phase in 0..=4 {
        list.push(plain("rusty", phase));
    }
    for (label, gave, moonlight) in [
        ("no-aid-no-artifact", false, false),
        ("no-aid-moonlight", false, true),
        ("aid-no-artifact", true, false),
        ("aid-moonlight", true, true),
    ] {
        list.push(scenario(
            "rusty",
            5,
            label,
            Seed {
                gave_first_aid: gave,
                items: if moonlight { &[124] } else { &[] },
                ..Seed::default()
            },
        ));
    }
    list.push(plain("rusty", 6));
    list.push(plain("galosh", 0));
    list.push(plain("galosh", 1));
    for (label, money) in [("broke", 0), ("funded", 100)] {
        list.push(scenario(
            "mole",
            0,
            label,
            Seed {
                money,
                ..Seed::default()
            },
        ));
    }
    for (label, money) in [("broke", 0), ("almost", 499), ("funded", 500)] {
        list.push(scenario(
            "parent",
            0,
            label,
            Seed {
                money,
                ..Seed::default()
            },
        ));
    }
    for (label, money) in [("broke", 0), ("funded", 500)] {
        list.push(scenario(
            "parent",
            1,
            label,
            Seed {
                money,
                ..Seed::default()
            },
        ));
    }
    for (label, money, battery) in [
        ("broke-empty", 0, false),
        ("broke-battery", 0, true),
        ("funded-empty", 500, false),
        ("funded-battery", 500, true),
    ] {
        list.push(scenario(
            "parent",
            2,
            label,
            Seed {
                money,
                items: if battery { &[125] } else { &[] },
                ..Seed::default()
            },
        ));
    }
    list.push(plain("parent", 3));
    list.push(plain("parent", 4));
    for phase in 0..=3 {
        list.push(plain("muzzle", phase));
    }
    for (label, money) in [("broke", 599), ("funded", 600)] {
        list.push(scenario(
            "gutalin",
            0,
            label,
            Seed {
                money,
                ..Seed::default()
            },
        ));
    }
    list.push(plain("gutalin", 1));
    for phase in 0..=2 {
        list.push(plain("hose", phase));
    }
    for phase in 0..=3 {
        list.push(plain("belomor", phase));
    }
    for (label, chose) in [("spared", false), ("agreed-to-kill", true)] {
        list.push(scenario(
            "kainazovskiy",
            0,
            label,
            Seed {
                chose_to_kill: chose,
                ..Seed::default()
            },
        ));
    }
    list.push(plain("kainazovskiy", 1));
    list.push(plain("kainazovskiy", 2));
    list.push(plain("coward", 0));
    for (label, items) in [
        ("no-kits", &[][..]),
        ("field-kit", &[101][..]),
        ("military-kit", &[102][..]),
        ("both-kits", &[101, 102][..]),
    ] {
        list.push(scenario(
            "whistler",
            0,
            label,
            Seed {
                items,
                ..Seed::default()
            },
        ));
    }
    list.push(plain("manikovskiy", 0));
    list.push(plain("cap", 0));
    for phase in 0..=2 {
        list.push(plain("kobold", phase));
    }
    list.push(plain("ghost", 0));
    for phase in 0..=1 {
        list.push(scenario(
            "radio",
            phase,
            "broadcast",
            Seed {
                radio_available: true,
                ..Seed::default()
            },
        ));
    }
    list
}

fn speaker_id(dialogue: &str) -> i16 {
    SPEAKERS
        .iter()
        .find(|(name, _, _)| *name == dialogue)
        .unwrap()
        .1
}

fn set_speaker_phase(state: &mut GameState, speaker: i16, phase: i8) {
    use xdialogue::speaker;
    let fields = &mut state.fields;
    match speaker {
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
        _ => panic!("unknown speaker {speaker}"),
    }
}

/// The transliteration, driven exactly as the game drives it.
struct Reference {
    state: GameState,
    world: World,
    hud: HudTimingState,
    effects: Vec<GameplayInputEffect>,
}

#[derive(Debug, PartialEq)]
struct RefView {
    speech: usize,
    choices: Vec<usize>,
    terminal: bool,
}

impl Reference {
    fn begin(scenario: &Scenario) -> Self {
        let speaker = speaker_id(scenario.dialogue);
        let mut state = GameState::new();
        let mut world = World::default();
        let mut hud = HudTimingState::default();
        world.world_mode = WorldMode::Playing;
        world.previous_world_mode = WorldMode::Playing;
        // Interactive 0 of sublevel 0 carries this speaker's trigger code so
        // `setDialogueTriggerCode(..., NONE)` is observable.
        world.interactive_records[0][0][level_limits::level_record::INTERACTIVE_TRIGGER_CODE] =
            speaker as f32;

        // Real conversations only happen after `resetForNewGame`: level 1,
        // the Fort-12 pistol in inventory slot 0, kobold phase 1.
        inventory::reset_for_new_game(&mut state, &mut hud, &mut world).unwrap();
        state.fields.money_balance = i16::try_from(scenario.seed.money).unwrap();
        state.fields.gave_first_aid_to_whistler = scenario.seed.gave_first_aid;
        state.fields.chose_to_kill_manikovskiy = scenario.seed.chose_to_kill;
        state.fields.radio_available = scenario.seed.radio_available;
        for item in scenario.seed.items {
            inventory::add_inventory_item(&mut state, &mut hud, &mut world, *item).unwrap();
        }
        set_speaker_phase(&mut state, speaker, i8::try_from(scenario.phase).unwrap());

        let mut effects = Vec::new();
        xdialogue::begin_dialogue(&mut state, &mut world, &mut effects, speaker, 0);
        let opened = effects
            .iter()
            .any(|effect| matches!(effect, GameplayInputEffect::BeginDialogueHud));
        assert!(
            opened,
            "{}: reference conversation opens",
            scenario.dialogue
        );
        // `beginDialogue` enters world mode 9 synchronously, exactly as the
        // bytecode orders it before `GameState.update`'s tail.
        assert_eq!(world.world_mode, WorldMode::Dialogue);
        Self {
            state,
            world,
            hud,
            effects,
        }
    }

    fn open(&self) -> bool {
        self.world.world_mode == WorldMode::Dialogue
    }

    /// The rendered dialogue state: `Hud.drawDialogueTitle` shows
    /// `textIds[2 * pair]`, and `Hud.drawDialogueOptions` walks the layout
    /// exactly as mirrored here (option text selection only; scrolling and
    /// fonts are presentation).
    fn view(&self) -> RefView {
        let ids = self.state.fields.dialogue_text_ids.as_ref().unwrap();
        let layout = self.state.fields.dialogue_choice_layout.as_ref().unwrap();
        let pair = self.state.fields.dialogue_text_pair_index as i32;
        let node = self.state.fields.dialogue_node_index as i32;
        let terminal = self.state.fields.dialogue_terminal_state;
        let speech = ids[(2 * pair) as usize];
        let mut choices = Vec::new();
        if !terminal && !layout.is_empty() {
            let count = layout[node as usize];
            let mut option_index = 0i32;
            for _ in 0..count {
                let text_index = (pair + option_index) * 2 + 1;
                choices.push(ids[text_index as usize] as usize);
                let nested_index = node + 1 + option_index;
                let nested = if nested_index > layout.len() as i32 - 1 {
                    0
                } else {
                    layout[nested_index as usize] as i32
                };
                option_index += if nested > 1 { nested + 1 } else { nested };
            }
        }
        RefView {
            speech: speech as usize,
            choices,
            terminal,
        }
    }

    /// One selection plus FIRE, mirroring `GameState.handleDialogueInput`:
    /// arrow presses clamp within the current choice count, and FIRE either
    /// dismisses a terminal line or advances the conversation.
    fn press(&mut self, choice: usize) {
        let layout = self.state.fields.dialogue_choice_layout.clone().unwrap();
        if !layout.is_empty() {
            let node = self.state.fields.dialogue_node_index;
            let count = layout[node as usize];
            self.state.fields.current_dialogue_choice_count = count;
            let mut selected = self.state.fields.selected_dialogue_choice;
            for _ in 0..count {
                selected = (selected - 1).max(0);
            }
            for _ in 0..choice {
                selected = (selected + 1).min(count - 1);
            }
            self.state.fields.selected_dialogue_choice = selected;
        }
        if self.state.fields.dialogue_terminal_state {
            let previous = self.world.previous_world_mode;
            world_mode::set_world_mode(&mut self.world, previous);
            return;
        }
        xdialogue::advance_dialogue(
            &mut self.state,
            &mut self.world,
            &mut self.hud,
            &mut self.effects,
        )
        .unwrap();
    }

    fn dismiss(&mut self) {
        self.press(0);
    }

    fn item_counts(&self) -> BTreeMap<i16, u32> {
        let mut counts = BTreeMap::new();
        let live = &self.state.fields.inventory_item_ids
            [..self.state.fields.inventory_item_count as usize];
        for id in live.iter().chain(&self.state.fields.quest_item_ids) {
            if *id != -1 && *id != 0 {
                *counts.entry(*id).or_insert(0) += 1;
            }
        }
        counts
    }
}

fn candidate_view_slots(view: &DialogueView) -> (Vec<usize>, Vec<usize>) {
    let speech = view
        .speech
        .iter()
        .map(|speech| text_slot(speech.text.as_str()))
        .collect();
    let choices = view
        .choices
        .iter()
        .map(|choice| text_slot(choice.text.as_str()))
        .collect();
    (speech, choices)
}

fn text_slot(key: &str) -> usize {
    key.strip_prefix("dialogue-line-")
        .expect("dialogue keys are ledger slots")
        .parse()
        .unwrap()
}

fn content() -> Option<&'static Arc<ContentDatabase>> {
    static CONTENT: OnceLock<Option<Arc<ContentDatabase>>> = OnceLock::new();
    CONTENT
        .get_or_init(|| {
            let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../../_originals/nokia-n70_ru.jar");
            let bytes = fs::read(path).ok()?;
            Some(Arc::new(ContentDatabase::import_jar(&bytes).unwrap()))
        })
        .as_ref()
}

fn candidate_begin(content: &Arc<ContentDatabase>, scenario: &Scenario) -> GameSession {
    let mut game = GameSession::new(Arc::clone(content), GameConfig::default()).unwrap();
    // The same new-game baseline the reference gets from resetForNewGame:
    // the pistol in carried slot 0. The seed then splits the way
    // `addInventoryItem` splits it — quest IDs fill the separate five-slot
    // quest tail and never touch the carried order.
    let mut inventory_types = vec![116i16];
    let mut quest_items = Vec::new();
    for raw in scenario.seed.items {
        if (127..=129).contains(raw) {
            quest_items.push(*raw);
        } else {
            inventory_types.push(*raw);
        }
    }
    let mut flags = BTreeSet::new();
    if scenario.seed.gave_first_aid {
        flags.insert("gave-first-aid-to-whistler".to_string());
    }
    if scenario.seed.chose_to_kill {
        flags.insert("chose-to-kill-manikovskiy".to_string());
    }
    if scenario.seed.radio_available {
        flags.insert("radio-available".to_string());
    }
    let inventory: Vec<_> = inventory_types
        .into_iter()
        .enumerate()
        .map(|(index, item_type)| stalker_engine::items::InventoryItem {
            id: stalker_engine::items::InventoryItemId(index as u32 + 1),
            item_type: stalker_engine::items::ItemId(item_type),
        })
        .collect();
    let snapshot = GameSnapshot {
        content_fingerprint: content.fingerprint(),
        now_milliseconds: 0,
        random_state: 1,
        paused: false,
        flags,
        dialogue_phases: BTreeMap::from([(scenario.dialogue.to_string(), scenario.phase)]),
        inventory,
        next_inventory_item_id: 1 + scenario.seed.items.len() as u32 + 1,
        quest_items: quest_items
            .into_iter()
            .map(stalker_engine::items::ItemId)
            .collect(),
        money: scenario.seed.money,
        attributes: BTreeMap::from([("player-level".to_string(), 1)]),
        entity_triggers: BTreeMap::new(),
        unlocked_locations: BTreeSet::new(),
        closed_locations: BTreeSet::new(),
        repeatable_locations: BTreeSet::new(),
        pending_travel_location: None,
        pending_encounter: None,
        ending_triggered: false,
        level: None,
        gameplay: None,
        hostile_conversions: 0,
        entities: Vec::new(),
        active_dialogue: None,
    };
    game.restore(SaveGame { snapshot }).unwrap();
    game.start_dialogue(&DialogueId::new(scenario.dialogue).unwrap(), scenario.phase)
        .unwrap();
    game
}

/// Replays one choice prefix on both sides, comparing the rendered state
/// before every press.
fn replay(
    content: &Arc<ContentDatabase>,
    scenario: &Scenario,
    prefix: &[usize],
) -> (Reference, GameSession) {
    let mut reference = Reference::begin(scenario);
    let mut game = candidate_begin(content, scenario);
    for (step, &choice) in prefix.iter().enumerate() {
        let context = format!(
            "{} phase {} [{}] step {step} prefix {prefix:?}",
            scenario.dialogue, scenario.phase, scenario.label
        );
        let view = game.dialogue_view().unwrap().unwrap();
        assert!(!view.finished, "{context}: candidate still open");
        assert!(reference.open(), "{context}: reference still open");
        compare_views(&context, &reference.view(), &view);
        reference.press(choice);
        game.advance(
            100 * (step as u64 + 1),
            [InputCommand::DialogueChoice { index: choice }],
        )
        .unwrap();
    }
    (reference, game)
}

fn compare_views(context: &str, reference: &RefView, candidate: &DialogueView) {
    let (speech, choices) = candidate_view_slots(candidate);
    assert_eq!(speech, vec![reference.speech], "{context}: speech slot");
    assert_eq!(choices, reference.choices, "{context}: choice slots");
    assert!(!reference.terminal, "{context}: reference is not terminal");
}

fn assert_states_match(
    context: &str,
    scenario: &Scenario,
    reference: &Reference,
    game: &mut GameSession,
) {
    let snapshot = game.snapshot();
    let fields = &reference.state.fields;

    assert_eq!(
        fields.money_balance as i32, snapshot.money,
        "{context}: money"
    );
    assert_eq!(
        fields.experience_points as i32,
        snapshot.attributes.get("experience").copied().unwrap_or(0),
        "{context}: experience"
    );
    assert_eq!(
        fields.player_level as i32,
        snapshot
            .attributes
            .get("player-level")
            .copied()
            .unwrap_or(0),
        "{context}: player level"
    );
    for key in snapshot.attributes.keys() {
        assert!(
            matches!(key.as_str(), "experience" | "player-level"),
            "{context}: unexpected attribute {key}"
        );
    }

    for (flag, expected) in [
        (
            "gave-first-aid-to-whistler",
            fields.gave_first_aid_to_whistler,
        ),
        (
            "chose-to-kill-manikovskiy",
            fields.chose_to_kill_manikovskiy,
        ),
        ("radio-available", fields.radio_available),
        ("map-available", fields.map_available),
        ("ending-cutscene-active", fields.ending_cutscene_active),
    ] {
        assert_eq!(
            snapshot.flags.contains(flag),
            expected,
            "{context}: flag {flag}"
        );
    }
    for flag in &snapshot.flags {
        assert!(
            KNOWN_FLAGS.contains(&flag.as_str()),
            "{context}: unexpected flag {flag}"
        );
    }

    for (name, speaker, initial) in SPEAKERS {
        let reference_phase = xdialogue::phase_for_speaker(&reference.state, speaker) as i32;
        let candidate_phase = snapshot
            .dialogue_phases
            .get(name)
            .copied()
            .unwrap_or(initial);
        assert_eq!(reference_phase, candidate_phase, "{context}: {name} phase");
    }

    let reference_items = reference.item_counts();
    for raw in reference_items.keys() {
        assert!(
            ITEMS.iter().any(|(id, _)| id == raw),
            "{context}: reference holds unmapped item {raw}"
        );
    }
    // The candidate's one owner is a pair of ordered lists; counting is a
    // scan, exactly as it is on the reference side.
    let mut candidate_items = BTreeMap::<i16, u32>::new();
    for item in &snapshot.inventory {
        *candidate_items.entry(item.item_type.0).or_insert(0) += 1;
    }
    for raw in &snapshot.quest_items {
        *candidate_items.entry(raw.0).or_insert(0) += 1;
    }
    for (raw, name) in ITEMS {
        assert_eq!(
            reference_items.get(&raw).copied().unwrap_or(0),
            candidate_items.get(&raw).copied().unwrap_or(0),
            "{context}: item {name}"
        );
    }
    for raw in candidate_items.keys() {
        assert!(
            ITEMS.iter().any(|(id, _)| id == raw),
            "{context}: unexpected candidate item {raw}"
        );
    }

    let pending_raw = snapshot.pending_travel_location.as_deref().map(|location| {
        LOCATIONS
            .iter()
            .find(|(_, name)| *name == location)
            .unwrap_or_else(|| panic!("{context}: unknown travel target {location}"))
            .0
    });
    for raw in 0..level_limits::MAX_LOCATIONS {
        let name = LOCATIONS
            .iter()
            .find(|(id, _)| *id == raw)
            .map(|(_, name)| *name);
        let unlocked = reference.world.location_unlocked[raw];
        let closed = reference.world.location_closed[raw];
        match name {
            Some(name) => {
                assert_eq!(
                    snapshot.unlocked_locations.contains(name),
                    unlocked,
                    "{context}: location {name} unlocked"
                );
                if pending_raw != Some(raw) {
                    assert_eq!(
                        snapshot.closed_locations.contains(name),
                        closed,
                        "{context}: location {name} closed"
                    );
                }
            }
            None => {
                assert!(
                    !unlocked && !closed,
                    "{context}: unnamed location {raw} moved"
                );
            }
        }
    }
    match pending_raw {
        Some(raw) => {
            assert_eq!(
                reference.world.world_mode,
                WorldMode::LoadRequested,
                "{context}: travel"
            );
            assert_eq!(
                reference.world.current_location_id, raw as i32,
                "{context}: travel target"
            );
            assert!(
                reference.world.location_closed[raw],
                "{context}: travel closes the location"
            );
            assert!(!reference.world.location_repeatable[raw]);
        }
        None => {
            assert_ne!(
                reference.world.world_mode,
                WorldMode::LoadRequested,
                "{context}: no travel"
            );
        }
    }

    let trigger = world_updates::get_dialogue_trigger_code(&reference.world, 0).unwrap();
    let own = EntityId::new(scenario.dialogue).unwrap();
    assert_eq!(
        snapshot
            .entity_triggers
            .get(own.as_str())
            .map(String::as_str),
        (trigger == 0).then_some("none"),
        "{context}: entity trigger"
    );
    for entity in snapshot.entity_triggers.keys() {
        assert_eq!(
            entity,
            own.as_str(),
            "{context}: unexpected trigger {entity}"
        );
    }

    let reference_ending = reference.world.world_mode == WorldMode::Ending;
    assert_eq!(
        reference
            .effects
            .iter()
            .any(|effect| matches!(effect, GameplayInputEffect::ResetPlayerCount)),
        reference_ending,
        "{context}: ending effects agree"
    );
    assert_eq!(
        snapshot.ending_triggered, reference_ending,
        "{context}: ending"
    );
}

#[derive(Default)]
struct Stats {
    paths: usize,
    inert_edges: usize,
    steps: usize,
}

fn normalized(mut snapshot: GameSnapshot) -> GameSnapshot {
    snapshot.now_milliseconds = 0;
    snapshot
}

fn explore(
    content: &Arc<ContentDatabase>,
    scenario: &Scenario,
    prefix: &mut Vec<usize>,
    stats: &mut Stats,
) {
    assert!(prefix.len() < 16, "runaway conversation");
    let context = format!(
        "{} phase {} [{}] prefix {prefix:?}",
        scenario.dialogue, scenario.phase, scenario.label
    );
    let (mut reference, mut game) = replay(content, scenario, prefix);
    stats.steps += prefix.len();
    let view = game.dialogue_view().unwrap().unwrap();

    if view.finished {
        // Either a terminal line the player dismisses, or a silent exit.
        if reference.open() {
            let reference_view = reference.view();
            assert!(
                reference_view.terminal || reference_view.choices.is_empty(),
                "{context}: reference shows no further choices"
            );
            let (speech, choices) = candidate_view_slots(&view);
            assert_eq!(
                speech,
                vec![reference_view.speech],
                "{context}: terminal speech"
            );
            assert!(choices.is_empty(), "{context}: terminal has no choices");
            reference.dismiss();
        } else {
            assert!(
                view.speech.is_empty(),
                "{context}: silent exits render no text"
            );
        }
        assert!(!reference.open(), "{context}: reference closed");
        assert!(
            game.close_finished_dialogue(),
            "{context}: candidate closed"
        );
        assert_states_match(&context, scenario, &reference, &mut game);
        stats.paths += 1;
        return;
    }

    assert!(reference.open(), "{context}: both sides still open");
    let reference_view = reference.view();
    compare_views(&context, &reference_view, &view);
    assert_states_match(&context, scenario, &reference, &mut game);

    let before = normalized(game.snapshot());
    for index in 0..view.choices.len() {
        if view.choices[index].target == view.node {
            // A gated choice whose condition currently fails: the original
            // renders it and ignores the press. Take it once and require
            // both sides to stand still.
            let inert_context = format!("{context} inert choice {index}");
            let (inert_reference, mut inert_game) = replay(content, scenario, prefix);
            let mut inert_reference = inert_reference;
            inert_reference.press(index);
            inert_game
                .advance(
                    100 * (prefix.len() as u64 + 1),
                    [InputCommand::DialogueChoice { index }],
                )
                .unwrap();
            assert!(
                inert_reference.open(),
                "{inert_context}: reference unchanged"
            );
            assert_eq!(
                inert_reference.view(),
                reference_view,
                "{inert_context}: view"
            );
            assert_eq!(
                normalized(inert_game.snapshot()),
                before,
                "{inert_context}: candidate unchanged"
            );
            assert_states_match(&inert_context, scenario, &inert_reference, &mut inert_game);
            stats.inert_edges += 1;
        } else {
            prefix.push(index);
            explore(content, scenario, prefix, stats);
            prefix.pop();
        }
    }
}

#[test]
fn every_branch_of_every_dialogue_matches_the_transliteration() {
    let Some(content) = content() else {
        eprintln!("corpus absent; skipping the dialogue branch oracle");
        return;
    };
    let mut verified_phases = BTreeSet::new();
    let mut stats = Stats::default();
    for scenario in scenarios() {
        explore(content, &scenario, &mut Vec::new(), &mut stats);
        verified_phases.insert((scenario.dialogue.to_string(), scenario.phase));
    }

    // Every phase the ledger claims verified must actually have been walked.
    let ledger: Ledger = toml::from_str(N70_DIALOGUE_LEDGER).unwrap();
    let mut ledger_phases = BTreeSet::new();
    for entry in &ledger.dialogues {
        assert!(entry.verified, "{} is marked verified", entry.id);
        for phase in &entry.phases {
            ledger_phases.insert((entry.id.clone(), *phase));
        }
    }
    assert_eq!(verified_phases, ledger_phases, "phase coverage is complete");
    eprintln!(
        "verified {} dialogue phases: {} complete paths, {} inert gated edges, {} compared steps",
        verified_phases.len(),
        stats.paths,
        stats.inert_edges,
        stats.steps
    );
    assert!(stats.paths >= 100, "walked {} complete paths", stats.paths);
    assert!(
        stats.inert_edges >= 10,
        "took {} inert edges",
        stats.inert_edges
    );
}

/// Hose's delivered state is phase -1 (`EXHAUSTED`): the original
/// `beginDialogue` returns before opening anything, and the DSL graph
/// carries no such phase, so the interaction dispatcher must keep the
/// guard.
#[test]
fn exhausted_hose_opens_no_conversation_on_either_side() {
    let mut state = GameState::new();
    let mut world = World::default();
    state.fields.hose_dialogue_phase = -1;
    let mut effects = Vec::new();
    xdialogue::begin_dialogue(
        &mut state,
        &mut world,
        &mut effects,
        xdialogue::speaker::HOSE,
        0,
    );
    assert!(effects.is_empty());
    assert!(state.fields.dialogue_text_ids.is_none());

    let Some(content) = content() else {
        return;
    };
    let graph = content.dialogue(&DialogueId::new("hose").unwrap()).unwrap();
    assert!(!graph.phases.contains_key("-1"));
    let mut game = GameSession::new(Arc::clone(content), GameConfig::default()).unwrap();
    assert!(game
        .start_dialogue(&DialogueId::new("hose").unwrap(), -1)
        .is_err());
}

#[derive(Debug, Deserialize)]
struct Ledger {
    dialogues: Vec<LedgerEntry>,
}

#[derive(Debug, Deserialize)]
struct LedgerEntry {
    id: String,
    speaker_id: i16,
    name_text_slot: usize,
    phases: Vec<i32>,
    initial_phase: i32,
    table_slots: Vec<usize>,
    verified: bool,
}

/// The ledger's table accounting must equal the transliterated tables the
/// original bytecode carries: same phase counts, same new-game phases, and
/// the same live text slots (dead -1 entries excluded).
#[test]
fn ledger_tables_match_the_transliterated_dialogue_tables() {
    let ledger: Ledger = toml::from_str(N70_DIALOGUE_LEDGER).unwrap();
    assert_eq!(ledger.dialogues.len(), 18);
    for entry in &ledger.dialogues {
        let mut state = GameState::new();
        assert_eq!(
            xdialogue::choice_layout_count(&state, entry.speaker_id),
            entry.phases.len(),
            "{} phase count",
            entry.id
        );
        assert_eq!(
            stalker_game_xlat::hud::dialogue_speaker_text_id(entry.speaker_id) as usize,
            entry.name_text_slot,
            "{} display-name slot",
            entry.id
        );
        assert_eq!(
            xdialogue::phase_for_speaker(&state, entry.speaker_id) as i32,
            entry.initial_phase,
            "{} new-game phase",
            entry.id
        );
        let mut slots = BTreeSet::new();
        for phase in &entry.phases {
            set_speaker_phase(&mut state, entry.speaker_id, i8::try_from(*phase).unwrap());
            let mut effects = Vec::new();
            let mut world = World::default();
            xdialogue::begin_dialogue(&mut state, &mut world, &mut effects, entry.speaker_id, 0);
            for id in state.fields.dialogue_text_ids.as_ref().unwrap() {
                if *id != -1 {
                    slots.insert(*id as usize);
                }
            }
        }
        let expected: BTreeSet<usize> = entry.table_slots.iter().copied().collect();
        assert_eq!(slots, expected, "{} table slots", entry.id);
    }
}
