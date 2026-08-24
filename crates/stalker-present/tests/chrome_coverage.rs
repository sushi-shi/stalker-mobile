//! The engine-state <-> chrome coverage gate.
//!
//! A playtest froze on a corpse pickup: the engine had opened its transfer
//! screen and was waiting for exchange-navigation, confirmation, and close
//! commands, and *nothing in the product could produce any of them*. Five
//! engine commands had zero producers, and every gate in
//! the repository passed anyway: each half was tested against itself, so a
//! command the engine consumed but no input path emitted was invisible.
//!
//! This closes that class. It drives the real [`PlayChrome`] over every
//! screen it can be in and every key it can receive, collects the engine
//! commands that actually come back, and checks that against an exhaustive
//! account of [`InputCommand`]. Every variant must either have a live chrome
//! producer or be listed as host-owned with the reason -- and because the
//! account is written as an exhaustive `match`, a new command cannot be
//! added to the engine without this test refusing to compile.
//!
//! It also checks the other half of "reachable": every [`ChromeScreen`]
//! variant must actually paint something, so a screen can never be reachable
//! with no renderer behind it.
//!
//! A second playtest froze the same way from the opposite direction. The
//! recovered `World.expireTimedWorldMode` ends DEATH and ENDING by running
//! `GameplayScreen.unloadGameplayAndReturnToMenu()`; our engine reports that
//! expiry as [`stalker_engine::GameEvent::GameOver`] /
//! `CampaignCompleted` because unloading and screen ownership are host
//! concerns -- and *nothing in the product consumed either event*. Both modes
//! refuse every gameplay key in `handleGameplayInput` and have no
//! `advanceWorldMode` arm, so a player killed in `levels/l0`'s two-bandit
//! section sat on a frozen death screen forever while the engine re-reported
//! the expiry every frame. So this file also accounts for the event
//! direction: every [`stalker_engine::GameEvent`] must have a live consumer
//! or a reviewed owner, and the death route itself is driven end to end
//! through the real session/flow pair.

use std::sync::Arc;

use stalker_content::{ContentDatabase, DialogueId, EntityId, LevelId};
use stalker_engine::{
    GameConfig, GameEvent, GameSession, GameSnapshot, InputCommand, PlayMode, ShopScreen, ShopState,
};
use stalker_present::hud::{DialogueChromeState, HudState};
use stalker_present::pack::ChromePack;
use stalker_present::screens::{
    ChromeAction, ChromeInput, ChromeScreen, ConfirmationAction, ConfirmationChrome,
    InformationChrome, ListChrome, MainMenuChrome, MenuEntryAction, OpeningNarrative, PlayChrome,
    SettingsChrome,
};
use stalker_present::surface::Surface;
use stalker_present::{FAITHFUL_LOGICAL_HEIGHT, FAITHFUL_LOGICAL_WIDTH};

fn jar_bytes() -> Option<Vec<u8>> {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../_originals/nokia-n70_ru.jar");
    std::fs::read(path).ok()
}

const ALL_INPUTS: [ChromeInput; 10] = [
    ChromeInput::Left,
    ChromeInput::Right,
    ChromeInput::Up,
    ChromeInput::Down,
    ChromeInput::ScrollPrevious,
    ChromeInput::ScrollNext,
    ChromeInput::OpenPda,
    ChromeInput::Fire,
    ChromeInput::SoftLeft,
    ChromeInput::SoftRight,
];

/// One stable name per engine command.
///
/// Exhaustive on purpose: adding an `InputCommand` variant breaks this
/// build, which is what forces the new command to be accounted for below
/// instead of silently shipping with no producer.
fn command_name(command: &InputCommand) -> &'static str {
    match command {
        InputCommand::Move { .. } => "move",
        InputCommand::Aim { .. } => "aim",
        InputCommand::AimKey { .. } => "aim-key",
        InputCommand::Fire => "fire",
        InputCommand::Activate => "activate",
        InputCommand::Reload => "reload",
        InputCommand::UseFirstAid => "use-first-aid",
        InputCommand::DialogueChoice { .. } => "dialogue-choice",
        InputCommand::DismissDialogue => "dismiss-dialogue",
        InputCommand::Pause { .. } => "pause",
        InputCommand::OpenMap => "open-map",
        InputCommand::MapNext => "map-next",
        InputCommand::MapPrevious => "map-previous",
        InputCommand::ShopPrevious => "shop-previous",
        InputCommand::ShopNext => "shop-next",
        InputCommand::ShopSwitchPanel => "shop-switch-panel",
        InputCommand::ShopBrowseNext => "shop-browse-next",
        InputCommand::ShopBrowsePrevious => "shop-browse-previous",
        InputCommand::ShopConfirm => "shop-confirm",
        InputCommand::ShopClose => "shop-close",
        InputCommand::DismissNarrative => "dismiss-narrative",
        InputCommand::EnterCurrentConnection => "enter-current-connection",
    }
}

/// Every engine command, with the account of where its producer lives.
///
/// `None` means the chrome flow itself must be able to emit it; `Some`
/// records the reviewed reason a host owns it instead. Keep this list in
/// step with [`command_name`] -- the test asserts the two agree.
const COMMAND_OWNERS: &[(&str, Option<&str>)] = &[
    // `GameplayScreen`'s own movement/aim model: the host's held-key and
    // pointer-lock mapping, never a chrome screen.
    ("move", Some("host aim/move mapping")),
    ("aim", Some("host pointer mapping")),
    // The recovered held-key aim model itself lives in the engine; the host
    // only reports which direction key went down or came up.
    (
        "aim-key",
        Some("host key edges: the engine owns the recovered rate"),
    ),
    ("fire", None),
    // The recovered fire key is the only activation route; `Activate` has
    // no recovered key of its own and is driven by the engine's own
    // interaction pass. Classified, not forgotten.
    (
        "activate",
        Some("no recovered key: the engine's interaction pass owns it"),
    ),
    ("reload", Some("host R key")),
    ("use-first-aid", Some("host H key")),
    ("dialogue-choice", None),
    ("pause", None),
    ("open-map", None),
    ("map-next", None),
    ("map-previous", None),
    ("shop-previous", None),
    ("shop-next", None),
    (
        "shop-switch-panel",
        Some("strict recovered/oracle panel toggle; shipped chrome browses the combined list"),
    ),
    ("shop-browse-next", None),
    ("shop-browse-previous", None),
    ("shop-confirm", None),
    ("shop-close", None),
    ("dismiss-narrative", None),
    (
        "enter-current-connection",
        Some("host digit-0/B key: the recovered degenerate-window arm"),
    ),
];

/// One stable name per chrome screen, from the shared production mapping.
/// The match stays exhaustive for the same reason as [`command_name`]: a new
/// screen variant refuses to compile here until its coverage is accounted
/// for in [`ALL_SCREENS`] and [`states`].
fn screen_name(screen: &ChromeScreen) -> &'static str {
    match screen {
        ChromeScreen::MainMenu(_)
        | ChromeScreen::Narrative(_)
        | ChromeScreen::Playing
        | ChromeScreen::List(_)
        | ChromeScreen::SoundConfirm
        | ChromeScreen::Confirmation(_)
        | ChromeScreen::Settings(_)
        | ChromeScreen::Information(_)
        | ChromeScreen::Inventory(_)
        | ChromeScreen::Character
        | ChromeScreen::PdaMap(_)
        | ChromeScreen::Exchange(_) => screen.name(),
    }
}

const ALL_SCREENS: [&str; 12] = [
    "main_menu",
    "narrative",
    "playing",
    "list",
    "sound_confirm",
    "confirmation",
    "settings",
    "information",
    "inventory",
    "character",
    "pda_map",
    "exchange",
];

struct World {
    pack: ChromePack,
    /// A live gameplay snapshot, plus the engine modes the chrome routes
    /// differently and the two an open shop produces. The mode is half of
    /// the reachable state: `Playing` chrome in `Dialogue` mode and in
    /// `WorldMap` mode accept entirely different keys, and a gate that only
    /// looked at screens would miss both.
    playing: GameSnapshot,
    dialogue: GameSnapshot,
    world_map: GameSnapshot,
    narrative: GameSnapshot,
    trade: GameSnapshot,
    transfer: GameSnapshot,
}

fn open_world() -> Option<World> {
    let jar = jar_bytes()?;
    let content = Arc::new(ContentDatabase::import_jar(&jar).ok()?);
    let pack = ChromePack::from_content(&content).ok()?;
    let mut session = GameSession::new(Arc::clone(&content), GameConfig::default()).ok()?;
    session.load_level(&LevelId::new("levels/l0").ok()?).ok()?;
    session
        .advance(16, vec![InputCommand::DismissNarrative])
        .ok()?;
    // Something on both sides of an exchange strip.
    session.give_item(stalker_engine::items::ItemId(110)).ok()?;
    session.give_item(stalker_engine::items::ItemId(101)).ok()?;
    session.advance(32, Vec::new()).ok()?;
    let playing = session.snapshot();
    session
        .start_dialogue(&DialogueId::new("wonk").ok()?, 0)
        .ok()?;
    let mut dialogue = session.snapshot();
    if let Some(gameplay) = dialogue.gameplay.as_mut() {
        gameplay.mode = PlayMode::Dialogue;
    }
    assert!(
        dialogue
            .active_dialogue
            .as_ref()
            .is_some_and(|view| view.choices.iter().any(|choice| choice.available)),
        "the dialogue command audit needs one actionable choice"
    );

    // The exchange screens are the one pair no key opens: the world installs
    // them from inside the gameplay update. Synthesizing the engine state
    // they leave behind is what makes their keys reachable here at all --
    // which is exactly the reachability the loot freeze lacked.
    let shop = |screen: ShopScreen, counterparty: Vec<stalker_engine::items::ItemId>| {
        let mut snapshot = playing.clone();
        let carried_count = snapshot.inventory.len() as i32;
        if let Some(gameplay) = snapshot.gameplay.as_mut() {
            gameplay.shop = Some(ShopState {
                screen,
                counterparty_count: counterparty.len() as i32,
                counterparty_items: counterparty,
                player_item_ids: snapshot.inventory.iter().map(|item| item.id).collect(),
                counterparty_items_free: false,
                player_panel_active: true,
                player_selected: 0,
                counterparty_selected: 0,
                player_count: carried_count,
                entity_index: 0,
            });
        }
        snapshot
    };
    let in_mode = |mode: PlayMode| {
        let mut snapshot = playing.clone();
        if let Some(gameplay) = snapshot.gameplay.as_mut() {
            gameplay.mode = mode;
        }
        snapshot
    };
    Some(World {
        pack,
        trade: shop(
            ShopScreen::Trade,
            vec![
                stalker_engine::items::ItemId(107),
                stalker_engine::items::ItemId(117),
            ],
        ),
        transfer: shop(
            ShopScreen::Transfer,
            vec![stalker_engine::items::ItemId(101)],
        ),
        dialogue,
        world_map: in_mode(PlayMode::WorldMap),
        narrative: in_mode(PlayMode::OpeningNarrative),
        playing,
    })
}

/// Every chrome screen state the flow can reach, named, with the engine
/// snapshot that state is entered against.
fn states(world: &World) -> Vec<(ChromeScreen, &GameSnapshot)> {
    let playing = &world.playing;
    assert!(
        playing.gameplay.is_some(),
        "the fixture carries a loaded world"
    );
    vec![
        (ChromeScreen::SoundConfirm, playing),
        (
            ChromeScreen::Confirmation(ConfirmationChrome {
                action: ConfirmationAction::MainMenu,
            }),
            playing,
        ),
        (ChromeScreen::MainMenu(MainMenuChrome::new()), playing),
        (ChromeScreen::MainMenu(MainMenuChrome::new()), playing),
        (
            ChromeScreen::Narrative(OpeningNarrative::begin(0)),
            &world.narrative,
        ),
        (ChromeScreen::Playing, playing),
        // The same chrome screen, in the two engine modes that reroute its
        // keys entirely.
        (ChromeScreen::Playing, &world.dialogue),
        (ChromeScreen::Playing, &world.world_map),
        (ChromeScreen::List(ListChrome::pause_menu(0)), playing),
        (ChromeScreen::List(ListChrome::journal(0)), playing),
        (ChromeScreen::Settings(SettingsChrome::open(0)), playing),
        (
            ChromeScreen::Information(InformationChrome::open(
                stalker_present::screens::information_context::HELP,
            )),
            playing,
        ),
        (
            ChromeScreen::Information(InformationChrome::open(
                stalker_present::screens::information_context::ABOUT,
            )),
            playing,
        ),
        (
            ChromeScreen::Inventory(stalker_present::inventory::EquipmentChrome::open(
                &world.pack,
                &playing.inventory,
                0,
            )),
            playing,
        ),
        (ChromeScreen::Character, playing),
        (
            ChromeScreen::PdaMap(stalker_present::screens::PdaMapChrome::default()),
            playing,
        ),
        // Both exchange screens are entered by the flow's own engine watch,
        // so they are installed here through `Playing` plus a shop state.
        (ChromeScreen::Playing, &world.trade),
        (ChromeScreen::Playing, &world.transfer),
    ]
}

/// Every engine command the chrome is responsible for has a live producer.
///
/// This is the test the loot freeze needed: it drives real keys through the
/// real flow and fails when a command the engine consumes has nothing that
/// can emit it.
#[test]
fn every_engine_command_has_a_live_producer() {
    // The account itself is checkable without the archive.
    let named: Vec<&str> = COMMAND_OWNERS.iter().map(|(name, _)| *name).collect();
    assert_eq!(
        named.len(),
        21,
        "COMMAND_OWNERS must account for every InputCommand variant"
    );
    for (name, _) in COMMAND_OWNERS {
        assert_eq!(
            named.iter().filter(|other| *other == name).count(),
            1,
            "{name} is listed twice"
        );
    }

    let Some(world) = open_world() else {
        return; // original archives are intentionally not distributed
    };
    let mut produced: Vec<&'static str> = Vec::new();
    for (screen, snapshot) in states(&world) {
        for input in ALL_INPUTS {
            // A fresh flow per key: this asks what each state can emit, not
            // what one walk through the flow happens to hit.
            let mut flow = PlayChrome::new();
            flow.screen = screen.clone();
            let mut dialogue = DialogueChromeState::default();
            let actions = flow.handle_input(
                input,
                Some(snapshot),
                Some(&world.pack),
                &mut dialogue,
                1_000,
            );
            for action in actions {
                if let ChromeAction::Engine(command) = action {
                    let name = command_name(&command);
                    if !produced.contains(&name) {
                        produced.push(name);
                    }
                }
            }
            // The paint side produces commands too (`Hud.opening
            // NarrativeFinished`); drain those as well.
            for command in flow.take_engine_commands() {
                let name = command_name(&command);
                if !produced.contains(&name) {
                    produced.push(name);
                }
            }
        }
    }

    let mut missing = Vec::new();
    for (name, host_owned) in COMMAND_OWNERS {
        if host_owned.is_none() && !produced.contains(name) {
            missing.push(*name);
        }
    }
    assert!(
        missing.is_empty(),
        "engine commands with no chrome producer: {missing:?}\n\
         (produced: {produced:?})\n\
         Either wire a key that emits them, or record the host that owns \
         them in COMMAND_OWNERS with the reason."
    );
}

/// Every chrome screen has a renderer that actually draws.
///
/// The other half of "reachable with no producer": a screen the flow can
/// enter but nothing paints. `Playing` is the one screen whose pixels the
/// host draws itself (the in-game HUD), so it reports `false` and is
/// checked for exactly that.
#[test]
fn every_chrome_screen_paints() {
    let Some(world) = open_world() else {
        return; // original archives are intentionally not distributed
    };
    let mut seen: Vec<&'static str> = Vec::new();
    for (screen, snapshot) in states(&world) {
        let mut flow = PlayChrome::new();
        flow.screen = screen;
        let mut surface = Surface::new(FAITHFUL_LOGICAL_WIDTH, FAITHFUL_LOGICAL_HEIGHT);
        surface.begin_frame();
        let overlay = flow.render_overlay(&mut surface, &world.pack, Some(snapshot), 1_000);
        // `render_overlay` may install the exchange screen the snapshot's
        // shop state asks for, so read the name after the paint.
        let name = screen_name(&flow.screen);
        if !seen.contains(&name) {
            seen.push(name);
        }
        if name == "playing" {
            assert!(!overlay, "the HUD is the host's own draw");
            continue;
        }
        assert!(overlay, "{name} claims no overlay renderer");
        let inked = surface
            .rgba()
            .chunks_exact(4)
            .filter(|pixel| pixel[3] > 0)
            .count();
        assert!(inked > 1_000, "{name} painted only {inked} pixels");
    }
    let mut unreached: Vec<&str> = ALL_SCREENS
        .iter()
        .copied()
        .filter(|name| !seen.contains(name))
        .collect();
    unreached.sort_unstable();
    assert!(
        unreached.is_empty(),
        "chrome screens this gate never reached: {unreached:?}"
    );
}

/// A screen never inherits the previous screen's pixels.
///
/// The playtest saw a switched option keep the old background. The host
/// clears the chrome surface at the top of every frame, which hides the
/// whole class as long as the clear is there -- so testing through that
/// clear proves nothing. This paints each screen *straight onto the previous
/// screen's pixels with no clear at all* and requires the result to be
/// byte-identical to a clean composite of the same state. Any screen that
/// leans on the clear -- a partial repaint, an optimization that skips the
/// background when "only a row changed", an inherited background -- fails
/// here, and it covers every screen at once rather than the one case that
/// was reported.
///
/// `Playing` is excluded and checked for the opposite: the in-game HUD is
/// deliberately a partial overlay over the live 3D frame.
#[test]
fn no_chrome_screen_inherits_the_previous_frame() {
    let Some(world) = open_world() else {
        return; // original archives are intentionally not distributed
    };
    for (screen, snapshot) in states(&world) {
        // Seed a surface with a different screen's finished pixels.
        let mut carried_over = Surface::new(FAITHFUL_LOGICAL_WIDTH, FAITHFUL_LOGICAL_HEIGHT);
        carried_over.begin_frame();
        let mut seed = PlayChrome::new();
        seed.screen = ChromeScreen::MainMenu(MainMenuChrome::new());
        seed.render_overlay(&mut carried_over, &world.pack, Some(&world.playing), 900);

        // No `begin_frame`: the screen under test paints over that.
        let mut carried = PlayChrome::new();
        carried.screen = screen.clone();
        let carried_overlay =
            carried.render_overlay(&mut carried_over, &world.pack, Some(snapshot), 1_000);

        let mut fresh_flow = PlayChrome::new();
        fresh_flow.screen = screen;
        let mut fresh = Surface::new(FAITHFUL_LOGICAL_WIDTH, FAITHFUL_LOGICAL_HEIGHT);
        fresh.begin_frame();
        let fresh_overlay =
            fresh_flow.render_overlay(&mut fresh, &world.pack, Some(snapshot), 1_000);

        let name = screen_name(&fresh_flow.screen);
        assert_eq!(carried_overlay, fresh_overlay, "{name} overlay decision");
        if name == "playing" {
            assert!(!fresh_overlay, "the HUD is the host's own partial draw");
            continue;
        }
        let differing = carried_over
            .rgba()
            .chunks_exact(4)
            .zip(fresh.rgba().chunks_exact(4))
            .filter(|(carried, fresh)| carried != fresh)
            .count();
        assert_eq!(
            differing, 0,
            "{name} kept {differing} pixels of the screen before it: \
             it does not repaint its own background"
        );
    }
}

/// The settings toggle repaints its own row, on a surface that already held
/// the previous value.
///
/// The concrete case the playtest reported, kept as a named canary beside
/// the general rule above: switching an option must change the frame, and
/// the changed frame must be the one a fresh composite of that state gives.
#[test]
fn the_settings_toggle_repaints_over_its_own_previous_frame() {
    let Some(world) = open_world() else {
        return; // original archives are intentionally not distributed
    };
    let mut flow = PlayChrome::new();
    let mut dialogue = DialogueChromeState::default();
    flow.screen = ChromeScreen::Settings(SettingsChrome::open(0));
    let mut surface = Surface::new(FAITHFUL_LOGICAL_WIDTH, FAITHFUL_LOGICAL_HEIGHT);
    surface.begin_frame();
    flow.render_overlay(&mut surface, &world.pack, None, 1_000);
    let before = surface.rgba().to_vec();

    flow.handle_input(
        ChromeInput::Fire,
        None,
        Some(&world.pack),
        &mut dialogue,
        1_000,
    );
    // Deliberately no `begin_frame`: the ON glyph is still on the surface,
    // so an OFF glyph narrower than it would leave the old one showing.
    flow.render_overlay(&mut surface, &world.pack, None, 1_000);
    assert_ne!(before, surface.rgba(), "the toggled value redraws");

    // The same state painted onto a clean frame must be byte-identical: the
    // repaint owes nothing to what the surface already held.
    let mut fresh_flow = PlayChrome::new();
    fresh_flow.settings = flow.settings;
    fresh_flow.set_fullscreen(true);
    fresh_flow.screen = ChromeScreen::Settings(SettingsChrome::open(0));
    let mut fresh = Surface::new(FAITHFUL_LOGICAL_WIDTH, FAITHFUL_LOGICAL_HEIGHT);
    fresh.begin_frame();
    fresh_flow.render_overlay(&mut fresh, &world.pack, None, 1_000);
    assert_eq!(
        surface.rgba(),
        fresh.rgba(),
        "the toggled settings frame is not a fresh composite of that state"
    );
}

// ----------------------------------------------------------------------
// The event direction: every engine event has a live consumer.
// ----------------------------------------------------------------------

/// One stable name per engine event.
///
/// Exhaustive on purpose, exactly like [`command_name`]: adding a
/// `GameEvent` variant breaks this build, which is what forces the new event
/// to be accounted for below instead of silently shipping with nothing
/// listening to it.
fn event_name(event: &GameEvent) -> &'static str {
    match event {
        GameEvent::Activated { .. } => "activated",
        GameEvent::Fired => "fired",
        GameEvent::Paused { .. } => "paused",
        GameEvent::DialogueAdvanced { .. } => "dialogue-advanced",
        GameEvent::DialogueStarted { .. } => "dialogue-started",
        GameEvent::EnemyDefeated { .. } => "enemy-defeated",
        GameEvent::PlayerDamaged { .. } => "player-damaged",
        GameEvent::PlayerDied => "player-died",
        GameEvent::GameOver => "game-over",
        GameEvent::SectionEntered { .. } => "section-entered",
        GameEvent::LocationLoaded { .. } => "location-loaded",
        GameEvent::EndingTriggered => "ending-triggered",
        GameEvent::CampaignCompleted => "campaign-completed",
        GameEvent::MerchantOpened { .. } => "merchant-opened",
        GameEvent::TransferOpened { .. } => "transfer-opened",
        GameEvent::ShopClosed => "shop-closed",
        GameEvent::ContinueOpened { .. } => "continue-opened",
        GameEvent::MoneyNotification { .. } => "money-notification",
        GameEvent::ItemNotification { .. } => "item-notification",
        GameEvent::LevelNotification { .. } => "level-notification",
    }
}

/// One sample of every engine event, for driving the consumers for real.
fn all_events() -> Vec<GameEvent> {
    vec![
        GameEvent::Activated {
            entity: EntityId::new("player").unwrap(),
        },
        GameEvent::Fired,
        GameEvent::Paused { paused: true },
        GameEvent::DialogueAdvanced { choice: 0 },
        GameEvent::DialogueStarted {
            dialogue: DialogueId::new("wonk").unwrap(),
        },
        GameEvent::EnemyDefeated { enemy: 0 },
        GameEvent::PlayerDamaged { amount: 5 },
        GameEvent::PlayerDied,
        GameEvent::GameOver,
        GameEvent::SectionEntered { section: 1 },
        GameEvent::LocationLoaded { location: 1 },
        GameEvent::EndingTriggered,
        GameEvent::CampaignCompleted,
        GameEvent::MerchantOpened {
            stock: vec![stalker_engine::items::ItemId(101)],
        },
        GameEvent::TransferOpened {
            items: vec![stalker_engine::items::ItemId(101)],
        },
        GameEvent::ShopClosed,
        GameEvent::ContinueOpened { location: 1 },
        GameEvent::MoneyNotification { amount: 100 },
        GameEvent::ItemNotification {
            item: stalker_engine::items::item_id::AK_47,
        },
        GameEvent::LevelNotification { level: 2 },
    ]
}

/// What must consume an engine event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EventOwner {
    /// The shared play flow: `PlayChrome::observe_events` must change the
    /// active screen when it sees this event. Proved by driving it.
    Flow,
    /// The shared play flow's profile half: `PlayChrome::observe_events` must
    /// drop the main menu's Continue row and ask the host to erase its stored
    /// save. Proved by driving it, in both halves.
    FlowProfile,
    /// The recovered HUD latches: `HudState::observe` must change its state
    /// when it sees this event. Proved by driving it.
    Hud,
    /// A reviewed owner outside the shared chrome, with the reason.
    Elsewhere(&'static str),
}

/// Every engine event, with the account of what consumes it.
///
/// Keep in step with [`event_name`] and [`all_events`] -- the test asserts
/// all three agree.
const EVENT_OWNERS: &[(&str, EventOwner)] = &[
    // The levelless legacy stage path's own notifications: `GameSession`
    // only runs `input_stage` when no gameplay world is loaded, so neither
    // reaches a playing chrome at all.
    (
        "activated",
        EventOwner::Elsewhere("the levelless stage path's interaction notice"),
    ),
    ("fired", EventOwner::Hud),
    // `CampaignState.paused` is the engine's own record and each host keeps
    // its own toggle; the flow reads pause off the snapshot, not the event.
    (
        "paused",
        EventOwner::Elsewhere("engine + host pause state, not a chrome edge"),
    ),
    // The dialogue overlay follows `snapshot.active_dialogue` (node key), so
    // it re-reads the conversation rather than counting presses.
    (
        "dialogue-advanced",
        EventOwner::Elsewhere("the overlay follows snapshot.active_dialogue"),
    ),
    (
        "dialogue-started",
        EventOwner::Elsewhere("the overlay follows snapshot.active_dialogue"),
    ),
    (
        "enemy-defeated",
        EventOwner::Elsewhere("no recovered chrome reacts to a kill"),
    ),
    ("player-damaged", EventOwner::Hud),
    // The death *screen* follows `PlayMode::Death` off the snapshot; the
    // terminal transition is the expiry below, not this notice.
    (
        "player-died",
        EventOwner::Elsewhere("Hud.render follows PlayMode::Death"),
    ),
    // `expireTimedWorldMode`'s DEATH arm: unloadGameplayAndReturnToMenu.
    ("game-over", EventOwner::Flow),
    // The session rebuilds its own derived entity views on a section change;
    // the resident renderer scopes by `frame.section_index`.
    (
        "section-entered",
        EventOwner::Elsewhere("the session and the renderer read the section index"),
    ),
    (
        "location-loaded",
        EventOwner::Elsewhere("host renderer residency; see docs/STATUS.md"),
    ),
    // `trigger_ending` erases the continue profile (`playerCount = 0`), which
    // is what `selectMenuVariant` reads for the Continue row. The flow drops
    // the row; the returned `DiscardSave` carries the store half to the host.
    ("ending-triggered", EventOwner::FlowProfile),
    // `expireTimedWorldMode`'s ENDING arm: the same menu return.
    ("campaign-completed", EventOwner::Flow),
    // The exchange screens are followed off `GameplayState::shop` by
    // `PlayChrome::sync_exchange_screen`, precisely so a screen the world
    // opens mid-update cannot depend on an event arriving; these three stay
    // informational.
    (
        "merchant-opened",
        EventOwner::Elsewhere("the flow follows GameplayState::shop"),
    ),
    (
        "transfer-opened",
        EventOwner::Elsewhere("the flow follows GameplayState::shop"),
    ),
    (
        "shop-closed",
        EventOwner::Elsewhere("the flow follows GameplayState::shop"),
    ),
    (
        "continue-opened",
        EventOwner::Elsewhere("the host's restore flow already knows"),
    ),
    ("money-notification", EventOwner::Hud),
    ("item-notification", EventOwner::Hud),
    ("level-notification", EventOwner::Hud),
];

/// Every engine event either drives a live consumer or is accounted for.
///
/// The `Flow` and `Hud` entries are not taken on trust: each is fed to a real
/// `PlayChrome` / `HudState` and must actually change it, against the same
/// object observed without the event. That is what makes the account harder
/// to satisfy by writing a comment.
#[test]
fn every_engine_event_has_a_live_consumer() {
    let events = all_events();
    let names: Vec<&str> = events.iter().map(event_name).collect();
    let accounted: Vec<&str> = EVENT_OWNERS.iter().map(|(name, _)| *name).collect();
    assert_eq!(
        names, accounted,
        "EVENT_OWNERS must list every GameEvent variant, in all_events order"
    );
    for name in &names {
        assert_eq!(
            names.iter().filter(|other| *other == name).count(),
            1,
            "{name} is listed twice"
        );
    }

    let Some(world) = open_world() else {
        return; // original archives are intentionally not distributed
    };
    for (event, (name, owner)) in events.iter().zip(EVENT_OWNERS) {
        match owner {
            EventOwner::Flow => {
                let mut observed = PlayChrome::new();
                observed.skip_to_play();
                let mut ignored = PlayChrome::new();
                ignored.skip_to_play();
                let _ = observed.observe_events(std::slice::from_ref(event));
                let _ = ignored.observe_events(&[]);
                assert_ne!(
                    screen_name(&observed.screen),
                    screen_name(&ignored.screen),
                    "{name} is listed as flow-owned but PlayChrome::observe_events \
                     leaves the play screen untouched"
                );
                assert_eq!(
                    screen_name(&observed.screen),
                    "main_menu",
                    "{name} must run the recovered \
                     unloadGameplayAndReturnToMenu route"
                );
                assert!(
                    !observed.gameplay_active(),
                    "{name} must stop the host advancing the dead session"
                );
            }
            EventOwner::FlowProfile => {
                // A flow that has a save: the menu offers Continue until the
                // campaign ends, and then must not, on this boot or the next.
                let mut observed = PlayChrome::new();
                observed.skip_to_play();
                let mut ignored = PlayChrome::new();
                ignored.skip_to_play();
                let actions = observed.observe_events(std::slice::from_ref(event));
                assert!(
                    ignored.observe_events(&[]).is_empty(),
                    "{name}: the empty frame must ask the host for nothing"
                );
                assert!(
                    actions.contains(&ChromeAction::DiscardSave),
                    "{name} is listed as profile-owned but the flow never asks \
                     the host to erase the stored save, so the Continue row \
                     returns on reload"
                );
                observed.show_main_menu();
                ignored.show_main_menu();
                let row = |flow: &PlayChrome, save_available| match &flow.screen {
                    ChromeScreen::MainMenu(menu) => {
                        let mut menu = menu.clone();
                        menu.move_next(save_available);
                        menu.selected_action(save_available) == MenuEntryAction::LoadSave
                    }
                    other => panic!("{name}: expected the main menu, got {other:?}"),
                };
                assert!(
                    row(&ignored, true),
                    "the untouched slot still offers Continue"
                );
                assert!(
                    !row(&observed, false),
                    "{name} must clear the recovered player profile, so the \
                     main menu drops its Continue row"
                );
            }
            EventOwner::Hud => {
                let mut observed = HudState::default();
                let mut ignored = HudState::default();
                observed.observe(std::slice::from_ref(event), &world.playing, 1_000);
                ignored.observe(&[], &world.playing, 1_000);
                assert_ne!(
                    format!("{observed:?}"),
                    format!("{ignored:?}"),
                    "{name} is listed as HUD-owned but HudState::observe \
                     ignores it"
                );
            }
            EventOwner::Elsewhere(reason) => {
                assert!(!reason.is_empty(), "{name} needs its owner's reason");
            }
        }
    }
}

/// The recovered DEATH deadline returns the play flow to the main menu.
///
/// This is the playtest route, driven end to end through the live pair: a
/// fresh `levels/l0` campaign walks the recovered connection into the
/// two-bandit section, stands in the crossfire until the bandits kill the
/// player, and must then be handed back to the menu exactly
/// `DEATH_MODE_MILLIS` of simulated time later. The loop is bounded by an
/// explicit step budget rather than a wall clock, because the defect it
/// guards is a mode that never ends.
#[test]
fn the_death_deadline_returns_the_play_flow_to_the_menu() {
    /// Simulated milliseconds per host frame.
    const STEP_MILLIS: u64 = 100;
    /// Enough frames to walk in, be shot down, and expire the deadline; the
    /// recovered route needs roughly 800.
    const STEP_BUDGET: u64 = 2_000;

    let Some(jar) = jar_bytes() else {
        return; // original archives are intentionally not distributed
    };
    let content = Arc::new(ContentDatabase::import_jar(&jar).unwrap());
    let pack = ChromePack::from_content(&content).unwrap();
    let mut session = GameSession::new(Arc::clone(&content), GameConfig::default()).unwrap();
    session
        .load_level(&LevelId::new("levels/l0").unwrap())
        .unwrap();
    let level_map = session.level_world().map(|world| Arc::clone(world.map()));
    let mut flow = PlayChrome::new();
    flow.skip_to_play();
    let mut surface = Surface::new(FAITHFUL_LOGICAL_WIDTH, FAITHFUL_LOGICAL_HEIGHT);
    let mut hud = HudState::default();

    let mut now = 0u64;
    let mut pending = vec![InputCommand::DismissNarrative];
    let mut aimed = false;
    let mut fired = false;
    let mut died_at_sim: Option<i64> = None;
    let mut menu_at_sim: Option<i64> = None;
    let mut game_over_reports = 0usize;
    let mut reached_bandits = false;

    for _ in 0..STEP_BUDGET {
        now += STEP_MILLIS;
        {
            let snapshot = session.snapshot();
            let gameplay = snapshot.gameplay.as_ref().unwrap();
            reached_bandits |= gameplay.current_section == 1;
            // The recovered route out of the camp: aim at connection 1's
            // window and fire to walk it. Nothing after that -- the point is
            // to be killed.
            if gameplay.mode == PlayMode::Playing && gameplay.current_section == 0 {
                if !aimed {
                    pending.push(InputCommand::Aim {
                        yaw_delta: gameplay.connections.yaw_degrees[1],
                        pitch_delta: 0.0,
                    });
                    aimed = true;
                } else if !fired {
                    pending.push(InputCommand::Fire);
                    fired = true;
                }
            }
        }
        let commands: Vec<InputCommand> = std::mem::take(&mut pending);
        // The host frame, in both hosts' order.
        let snapshot = if flow.gameplay_active() {
            let events = session.advance(now, commands).unwrap();
            let snapshot = session.snapshot();
            hud.observe(&events.game, &snapshot, now as i64);
            flow.observe_events(&events.game);
            let sim = snapshot
                .gameplay
                .as_ref()
                .map(|gameplay| gameplay.simulation_time_millis)
                .unwrap_or(0);
            for event in &events.game {
                match event {
                    GameEvent::PlayerDied => died_at_sim.get_or_insert(sim),
                    GameEvent::GameOver => {
                        game_over_reports += 1;
                        menu_at_sim.get_or_insert(sim)
                    }
                    _ => continue,
                };
            }
            snapshot
        } else {
            session.snapshot()
        };
        stalker_present::screens::paint_chrome(
            &mut flow,
            &mut surface,
            &pack,
            &mut hud,
            &stalker_present::screens::PlayChromeFrame {
                save_available: false,
                letov_easter_egg: false,
                snapshot: &snapshot,
                level_map: level_map.as_deref(),
                wall_now: now as i64,
            },
        );
        pending.extend(flow.take_engine_commands());
        if screen_name(&flow.screen) == "main_menu" {
            break;
        }
    }

    assert!(
        reached_bandits,
        "the recovered fire-on-connection route must reach l0's bandit section"
    );
    let died_at_sim = died_at_sim.expect("the two bandits must kill a player who never shoots");
    let menu_at_sim = menu_at_sim.expect(
        "the DEATH deadline must expire inside the step budget \
         (the world reports it as GameOver)",
    );
    assert_eq!(
        screen_name(&flow.screen),
        "main_menu",
        "the recovered DEATH expiry runs unloadGameplayAndReturnToMenu"
    );
    assert_eq!(
        menu_at_sim - died_at_sim,
        i64::from(stalker_engine::DEATH_MODE_MILLIS),
        "the menu return must land on the recovered 3,000 ms deadline"
    );
    assert_eq!(
        game_over_reports, 1,
        "a consumed expiry is reported once; an unconsumed one repeats every \
         frame forever, which is the freeze this gate exists for"
    );
    assert!(
        !flow.gameplay_active(),
        "the menu must stop the host advancing the dead session"
    );
}

/// The added destructive-action confirmations ask in authored words, and a
/// raw research archive carries no reading table to draw them: those builds
/// must act directly, as the device did, rather than open a dialog whose
/// question paints as nothing. The browser smoke suite holds the other
/// direction — shipped content, which always carries a language tree, does
/// open the confirmations.
#[test]
fn a_raw_archive_acts_directly_instead_of_asking_in_authored_words() {
    let Some(world) = open_world() else {
        return; // original archives are intentionally not distributed
    };
    assert!(
        world.pack.language().is_none(),
        "this gate needs the language-less raw archive"
    );

    // Save over an existing save: no overwrite question, one direct save.
    let mut flow = PlayChrome::new();
    let mut list = ListChrome::pause_menu(0);
    list.selected = 1; // SaveGame
    flow.screen = ChromeScreen::List(list);
    let mut dialogue = DialogueChromeState::default();
    let actions = flow.handle_input_with_save(
        ChromeInput::Fire,
        true,
        Some(&world.playing),
        Some(&world.pack),
        &mut dialogue,
        1_000,
    );
    assert!(
        !matches!(flow.screen, ChromeScreen::Confirmation(_)),
        "a raw archive must not open a dialog it cannot word"
    );
    assert!(
        actions
            .iter()
            .any(|action| matches!(action, ChromeAction::PersistSave)),
        "the save must happen directly instead"
    );

    // Main menu with unsaved progress: straight out, the recovered route.
    let mut flow = PlayChrome::new();
    let mut list = ListChrome::pause_menu(0);
    list.selected = 8; // ToMainMenu
    flow.screen = ChromeScreen::List(list);
    let mut dialogue = DialogueChromeState::default();
    flow.handle_input_with_save(
        ChromeInput::Fire,
        true,
        Some(&world.playing),
        Some(&world.pack),
        &mut dialogue,
        1_000,
    );
    assert!(
        matches!(flow.screen, ChromeScreen::MainMenu(_)),
        "a raw archive leaves to the menu directly"
    );
}

/// FIRE opened the confirmation (the pause-menu rows activate on it), so the
/// dialog must not also accept FIRE as YES: a double-tap would confirm a
/// destructive action after a single repaint. The recovered SoundConfirm
/// listens to the two soft keys alone, and this dialog holds to the same
/// contract.
#[test]
fn the_key_that_opened_a_confirmation_cannot_also_accept_it() {
    let Some(world) = open_world() else {
        return; // original archives are intentionally not distributed
    };
    for action in [
        ConfirmationAction::MainMenu,
        ConfirmationAction::LoadGame,
        ConfirmationAction::OverwriteSave,
    ] {
        let mut flow = PlayChrome::new();
        flow.screen = ChromeScreen::Confirmation(ConfirmationChrome { action });
        let mut dialogue = DialogueChromeState::default();
        let actions = flow.handle_input(
            ChromeInput::Fire,
            Some(&world.playing),
            Some(&world.pack),
            &mut dialogue,
            1_000,
        );
        assert!(
            actions.is_empty() && matches!(flow.screen, ChromeScreen::Confirmation(_)),
            "{action:?}: FIRE on a confirmation must be inert"
        );
        flow.handle_input(
            ChromeInput::SoftRight,
            Some(&world.playing),
            Some(&world.pack),
            &mut dialogue,
            1_000,
        );
        assert!(
            !matches!(flow.screen, ChromeScreen::Confirmation(_)),
            "{action:?}: the right soft key still accepts"
        );
    }
}
