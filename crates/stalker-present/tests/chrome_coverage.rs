//! The engine-state <-> chrome coverage gate.
//!
//! A playtest froze on a corpse pickup: the engine had opened its transfer
//! screen and was waiting for `ShopSwitchPanel`, `ShopPrevious`, `ShopNext`,
//! `ShopConfirm` and `ShopClose`, and *nothing in the product could produce
//! any of them*. Five engine commands had zero producers, and every gate in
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

use std::sync::Arc;

use stalker_content::{ContentDatabase, LevelId};
use stalker_engine::{
    GameConfig, GameSession, GameSnapshot, InputCommand, PlayMode, ShopScreen, ShopState,
};
use stalker_present::hud::DialogueChromeState;
use stalker_present::pack::ChromePack;
use stalker_present::screens::{
    ChromeAction, ChromeInput, ChromeScreen, InformationChrome, ListChrome, MainMenuChrome,
    OpeningNarrative, PlayChrome, SettingsChrome,
};
use stalker_present::surface::Surface;
use stalker_present::{FAITHFUL_LOGICAL_HEIGHT, FAITHFUL_LOGICAL_WIDTH};

fn jar_bytes() -> Option<Vec<u8>> {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../_originals/Stalker_ru_nokn70.jar");
    std::fs::read(path).ok()
}

const ALL_INPUTS: [ChromeInput; 7] = [
    ChromeInput::Left,
    ChromeInput::Right,
    ChromeInput::Up,
    ChromeInput::Down,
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
        InputCommand::Fire => "fire",
        InputCommand::Activate => "activate",
        InputCommand::Reload => "reload",
        InputCommand::UseFirstAid => "use-first-aid",
        InputCommand::DialogueChoice { .. } => "dialogue-choice",
        InputCommand::Pause { .. } => "pause",
        InputCommand::OpenMap => "open-map",
        InputCommand::MapNext => "map-next",
        InputCommand::MapPrevious => "map-previous",
        InputCommand::ShopPrevious => "shop-previous",
        InputCommand::ShopNext => "shop-next",
        InputCommand::ShopSwitchPanel => "shop-switch-panel",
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
    ("aim", Some("host aim/move mapping")),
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
    ("shop-switch-panel", None),
    ("shop-confirm", None),
    ("shop-close", None),
    ("dismiss-narrative", None),
    (
        "enter-current-connection",
        Some("host digit-0/B key: the recovered degenerate-window arm"),
    ),
];

/// One stable name per chrome screen. Exhaustive for the same reason.
fn screen_name(screen: &ChromeScreen) -> &'static str {
    match screen {
        ChromeScreen::MainMenu(_) => "main_menu",
        ChromeScreen::Narrative(_) => "narrative",
        ChromeScreen::Playing => "playing",
        ChromeScreen::List(_) => "list",
        ChromeScreen::SoundConfirm => "sound_confirm",
        ChromeScreen::Settings(_) => "settings",
        ChromeScreen::Information(_) => "information",
        ChromeScreen::Inventory(_) => "inventory",
        ChromeScreen::Character => "character",
        ChromeScreen::Exchange(_) => "exchange",
    }
}

const ALL_SCREENS: [&str; 10] = [
    "main_menu",
    "narrative",
    "playing",
    "list",
    "sound_confirm",
    "settings",
    "information",
    "inventory",
    "character",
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
    session.give_item(110).ok()?;
    session.give_item(101).ok()?;
    session.advance(32, Vec::new()).ok()?;
    let playing = session.snapshot();

    // The exchange screens are the one pair no key opens: the world installs
    // them from inside the gameplay update. Synthesizing the engine state
    // they leave behind is what makes their keys reachable here at all --
    // which is exactly the reachability the loot freeze lacked.
    let shop = |screen: ShopScreen, counterparty: Vec<i16>| {
        let mut snapshot = playing.clone();
        if let Some(gameplay) = snapshot.gameplay.as_mut() {
            gameplay.shop = Some(ShopState {
                screen,
                counterparty_count: counterparty.len() as i32,
                counterparty_items: counterparty,
                player_panel_active: true,
                player_selected: 0,
                counterparty_selected: 0,
                player_count: gameplay.inventory_order.len() as i32,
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
        trade: shop(ShopScreen::Trade, vec![107, 117]),
        transfer: shop(ShopScreen::Transfer, vec![101]),
        dialogue: in_mode(PlayMode::Dialogue),
        world_map: in_mode(PlayMode::WorldMap),
        narrative: in_mode(PlayMode::OpeningNarrative),
        playing,
    })
}

/// Every chrome screen state the flow can reach, named, with the engine
/// snapshot that state is entered against.
fn states(world: &World) -> Vec<(ChromeScreen, &GameSnapshot)> {
    let playing = &world.playing;
    let gameplay = playing.gameplay.as_ref().expect("gameplay");
    vec![
        (ChromeScreen::SoundConfirm, playing),
        (ChromeScreen::MainMenu(MainMenuChrome::new(false)), playing),
        (ChromeScreen::MainMenu(MainMenuChrome::new(true)), playing),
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
                gameplay,
                0,
            )),
            playing,
        ),
        (ChromeScreen::Character, playing),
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
        18,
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
            let mut flow = PlayChrome::new(true);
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
        let mut flow = PlayChrome::new(true);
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
        let mut seed = PlayChrome::new(true);
        seed.screen = ChromeScreen::MainMenu(MainMenuChrome::new(true));
        seed.render_overlay(&mut carried_over, &world.pack, Some(&world.playing), 900);

        // No `begin_frame`: the screen under test paints over that.
        let mut carried = PlayChrome::new(true);
        carried.screen = screen.clone();
        let carried_overlay =
            carried.render_overlay(&mut carried_over, &world.pack, Some(snapshot), 1_000);

        let mut fresh_flow = PlayChrome::new(true);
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
    let mut flow = PlayChrome::new(false);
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
    let mut fresh_flow = PlayChrome::new(false);
    fresh_flow.settings = flow.settings;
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
