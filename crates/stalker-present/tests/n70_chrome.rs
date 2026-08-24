//! Corpus evidence for the recovered presentation chrome.
//!
//! Loads the real N70 archive, runs a live `GameSession` frame, and asserts
//! recovered pixels: the exact three-row health-bar colors at the recovered
//! composite coordinates, the HUD frame image, reticle sprite ink at the
//! screen center, the recovered full-screen text screens, the main menu, and
//! the opening narrative frame. The CPU reference renderer (`stalker-render`)
//! covers 3D scenes only, so these 2D screens are proven by exact-coordinate
//! canaries against the recovered arithmetic rather than by a differential
//! image comparison; PNG canaries land in `CARGO_TARGET_TMPDIR`.

use std::path::PathBuf;
use std::sync::Arc;

use stalker_content::{AuthoredLanguages, ContentDatabase, DialogueId, EntityId, LevelId};
use stalker_engine::{
    DialogueContext, DialogueMachine, GameConfig, GameEvent, GameSession, InputCommand, PlayMode,
};
use stalker_present::hud::{render_hud, ChromeFrame, HudState};
use stalker_present::pack::ChromePack;
use stalker_present::screens::{
    ChromeInput, ChromeScreen, MainMenuChrome, MenuEntryAction, PlayChrome,
};
use stalker_present::sprites::{composite_height, composite_id, composite_part_bounds};
use stalker_present::surface::Surface;
use stalker_present::{FAITHFUL_LOGICAL_HEIGHT, FAITHFUL_LOGICAL_WIDTH};

fn jar_bytes() -> Option<Vec<u8>> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_originals/nokia-n70_ru.jar");
    std::fs::read(path).ok()
}

fn surface() -> Surface {
    let mut surface = Surface::new(FAITHFUL_LOGICAL_WIDTH, FAITHFUL_LOGICAL_HEIGHT);
    surface.begin_frame();
    surface
}

fn inked_pixels(surface: &Surface) -> usize {
    surface
        .rgba()
        .chunks_exact(4)
        .filter(|pixel| pixel[3] > 0)
        .count()
}

fn save_png(name: &str, surface: &Surface) {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let image =
        image::RgbaImage::from_raw(surface.width(), surface.height(), surface.rgba().to_vec())
            .unwrap();
    image.save(&path).unwrap();
    eprintln!("chrome canary: {}", path.display());
}

#[test]
fn whistlers_rescue_reply_draws_the_localized_key_hint() {
    let Some(jar) = jar_bytes() else {
        return;
    };
    let content = Arc::new(ContentDatabase::import_jar(&jar).unwrap());
    let languages = AuthoredLanguages::shipped().unwrap();
    let pack = ChromePack::load(
        &|name| content.asset(name).map(|asset| asset.bytes().to_vec()),
        languages.set().clone(),
    )
    .unwrap();

    let mut world = GameSession::new(Arc::clone(&content), GameConfig::default()).unwrap();
    world
        .load_level(&LevelId::new("levels/l0").unwrap())
        .unwrap();
    world.advance(16, [InputCommand::DismissNarrative]).unwrap();

    let graph = content
        .dialogue(&DialogueId::new("whistler").unwrap())
        .cloned()
        .unwrap();
    let mut context = DialogueContext::default();
    context.push_inventory_item(stalker_engine::items::ItemId(101));
    let mut conversation = DialogueMachine::start(graph, 0, &mut context).unwrap();
    conversation.choose(0, &mut context).unwrap();
    conversation.choose(0, &mut context).unwrap();
    let reply = conversation.view(&context).unwrap();
    assert!(reply.finished);
    assert_eq!(
        reply.speech.last().unwrap().text.as_str(),
        "dialogue-line-162"
    );

    let mut with_hint = world.snapshot();
    with_hint.gameplay.as_mut().unwrap().mode = PlayMode::Dialogue;
    with_hint.active_dialogue = Some(reply.clone());
    let mut without_hint = with_hint.clone();
    without_hint
        .active_dialogue
        .as_mut()
        .unwrap()
        .speech
        .last_mut()
        .unwrap()
        .speaker = EntityId::new("rusty").unwrap();

    let render = |snapshot: &stalker_engine::GameSnapshot| {
        let mut output = surface();
        render_hud(
            &mut output,
            &pack,
            &ChromeFrame {
                snapshot,
                level_map: None,
                wall_now: 0,
                letov_easter_egg: false,
            },
            &mut HudState::default(),
        );
        output
    };
    let with_hint = render(&with_hint);
    let without_hint = render(&without_hint);
    let line_height = pack.font(0).height() as u32;
    let changed_first_title_pixels = ((12 + line_height)..(12 + line_height * 2))
        .flat_map(|y| (10..160).map(move |x| (x, y)))
        .filter(|&(x, y)| with_hint.pixel(x, y) != without_hint.pixel(x, y))
        .count();
    assert!(
        changed_first_title_pixels > 10,
        "Whistler's hint continues on the recovered reply's first visual line: {changed_first_title_pixels} changed pixels"
    );
    let changed_lower_title_pixels = ((12 + line_height * 2)..78)
        .flat_map(|y| (10..160).map(move |x| (x, y)))
        .filter(|&(x, y)| with_hint.pixel(x, y) != without_hint.pixel(x, y))
        .count();
    assert!(
        changed_lower_title_pixels > 50,
        "Whistler's localized continuation wraps through the remaining title band: {changed_lower_title_pixels} changed pixels"
    );
}

#[test]
fn real_jar_hud_chrome_draws_the_recovered_pixels() {
    let Some(jar) = jar_bytes() else {
        return;
    };
    let content = Arc::new(ContentDatabase::import_jar(&jar).unwrap());
    let pack = ChromePack::from_content(&content).unwrap();
    let mut session = GameSession::new(Arc::clone(&content), GameConfig::default()).unwrap();
    session
        .load_level(&LevelId::new("levels/l0").unwrap())
        .unwrap();
    // The fresh campaign opens on the recovered narrative mode; dismiss it
    // so the frame under test is the in-game HUD.
    let events = session
        .advance(16, vec![stalker_engine::InputCommand::DismissNarrative])
        .unwrap();
    let snapshot = session.snapshot();
    let mut state = HudState::default();
    state.observe(&events.game, &snapshot, 0);

    let mut hud = surface();
    let map = session.level_world().map(|world| Arc::clone(world.map()));
    render_hud(
        &mut hud,
        &pack,
        &ChromeFrame {
            snapshot: &snapshot,
            level_map: map.as_deref(),
            wall_now: 0,
            letov_easter_egg: false,
        },
        &mut state,
    );
    save_png("hud-playing.png", &hud);

    // The health bar: 55 * 100/100 wide, three one-pixel rows at the
    // recovered HEALTH_OVERLAY part-1 coordinates, outer rows 9251614 and
    // the center row 15704963.
    let bounds = composite_part_bounds(&pack, composite_id::HEALTH_OVERLAY, 1, 0);
    let bar_x = (bounds[0] + 1) as u32;
    let bar_y =
        ((bounds[1] + composite_height(&pack, composite_id::HEALTH_OVERLAY) / 2) - 1) as u32;
    let outer = [
        (9_251_614u32 >> 16) as u8,
        (9_251_614u32 >> 8) as u8,
        9_251_614u32 as u8,
        255,
    ];
    let center = [
        (15_704_963u32 >> 16) as u8,
        (15_704_963u32 >> 8) as u8,
        15_704_963u32 as u8,
        255,
    ];
    for column in [0u32, 27, 54] {
        assert_eq!(hud.pixel(bar_x + column, bar_y), outer, "top row {column}");
        assert_eq!(
            hud.pixel(bar_x + column, bar_y + 1),
            center,
            "center row {column}"
        );
        assert_eq!(
            hud.pixel(bar_x + column, bar_y + 2),
            outer,
            "bottom row {column}"
        );
    }
    // Past the recovered 55-pixel width the frame artwork shows through:
    // neither bar color continues.
    for row in 0..3 {
        let past = hud.pixel(bar_x + 55, bar_y + row);
        assert_ne!(past, outer, "bar row {row} ends at 55 pixels");
        assert_ne!(past, center, "bar row {row} ends at 55 pixels");
    }

    // The HUD frame image draws at the origin; the reticle inks pixels near
    // the screen center; the ammo readout inks the bottom band.
    assert!(
        inked_pixels(&hud) > 2_000,
        "HUD chrome inked {} pixels",
        inked_pixels(&hud)
    );
    let mut reticle_ink = 0;
    for y in 84..124 {
        for x in 68..108 {
            if hud.pixel(x, y)[3] > 0 {
                reticle_ink += 1;
            }
        }
    }
    assert!(reticle_ink > 20, "reticle ink at center: {reticle_ink}");

    // Weapon overlay: the pistol sprite occupies the lower-right corner.
    let weapon = &pack.weapons[0];
    let base = (208 - composite_height(&pack, composite_id::WEAPON_READOUT)) + 10;
    let weapon_x = 176 - weapon.width as i32;
    let weapon_y = base - weapon.height as i32;
    let mut weapon_ink = 0;
    for y in weapon_y.max(0)..(weapon_y + weapon.height as i32).min(208) {
        for x in weapon_x.max(0)..176 {
            if hud.pixel(x as u32, y as u32)[3] > 0 {
                weapon_ink += 1;
            }
        }
    }
    assert!(weapon_ink > 100, "weapon overlay ink: {weapon_ink}");

    // `autumn_camp` removes the first-person weapon presentation and its
    // weapon-specific bottom-HUD labels. Campaign inventory removal is owned
    // by the engine policy and tested at the session boundary.
    let mut unarmed = surface();
    let mut unarmed_state = state.clone();
    let mut unarmed_snapshot = snapshot.clone();
    unarmed_snapshot
        .gameplay
        .as_mut()
        .unwrap()
        .player_weapon_disabled = true;
    render_hud(
        &mut unarmed,
        &pack,
        &ChromeFrame {
            snapshot: &unarmed_snapshot,
            level_map: map.as_deref(),
            wall_now: 0,
            letov_easter_egg: false,
        },
        &mut unarmed_state,
    );
    let mut removed_weapon_pixels = 0;
    for y in weapon_y.max(0)..(weapon_y + weapon.height as i32).min(208) {
        for x in weapon_x.max(0)..176 {
            if hud.pixel(x as u32, y as u32) != unarmed.pixel(x as u32, y as u32) {
                removed_weapon_pixels += 1;
            }
        }
    }
    assert!(
        removed_weapon_pixels > 100,
        "the scene policy removed the weapon sprite: {removed_weapon_pixels} changed pixels"
    );
    assert_eq!(
        snapshot
            .gameplay
            .as_ref()
            .unwrap()
            .player
            .current_weapon_slot,
        stalker_engine::items::weapon_slot::PISTOL,
        "presentation does not rewrite equipped slots"
    );

    // A damaged frame draws the mirrored damage overlay pair on radiation.
    let mut damaged = state.clone();
    let gameplay = snapshot.gameplay.as_ref().unwrap();
    let sim = gameplay.simulation_time_millis as i32;
    damaged.observe(&[GameEvent::PlayerDamaged { amount: 5 }], &snapshot, 0);
    assert!(damaged.damage_overlay_active);
    assert_eq!(damaged.damage_overlay_until, sim + 500);

    // `if (!World.thirdPersonTransitionActive)`: the third-person walk hides
    // the whole weapon/reticle layer while the bottom HUD still draws.
    let mut third_person_snapshot = snapshot.clone();
    third_person_snapshot
        .gameplay
        .as_mut()
        .unwrap()
        .third_person_transition_active = true;
    let mut third_person_hud = surface();
    let mut third_person_state = HudState::default();
    render_hud(
        &mut third_person_hud,
        &pack,
        &ChromeFrame {
            snapshot: &third_person_snapshot,
            level_map: map.as_deref(),
            wall_now: 0,
            letov_easter_egg: false,
        },
        &mut third_person_state,
    );
    save_png("hud-third-person.png", &third_person_hud);
    let mut hidden_reticle_ink = 0;
    for y in 84..124 {
        for x in 68..108 {
            if third_person_hud.pixel(x, y)[3] > 0 {
                hidden_reticle_ink += 1;
            }
        }
    }
    assert_eq!(
        hidden_reticle_ink, 0,
        "no reticle during a third-person walk"
    );
    let mut hidden_weapon_ink = 0;
    for y in weapon_y.max(0)..(weapon_y + weapon.height as i32).min(208) {
        for x in weapon_x.max(0)..176 {
            if third_person_hud.pixel(x as u32, y as u32)[3] > 0 {
                hidden_weapon_ink += 1;
            }
        }
    }
    assert!(
        hidden_weapon_ink < weapon_ink,
        "the weapon sprite is gone; only the bottom readout inked ({hidden_weapon_ink} < {weapon_ink})"
    );
    assert!(
        inked_pixels(&third_person_hud) > 1_000,
        "the bottom HUD still draws"
    );

    // The money notification starts from the engine event and draws the
    // amount beside the recovered money symbol at mid-height; it expires
    // after the measured-FPS paint count, never earlier.
    let mut money_state = HudState::default();
    money_state.observe(
        &[GameEvent::MoneyNotification { amount: 250 }],
        &snapshot,
        0,
    );
    let money_region_ink = |surface: &Surface| {
        let mut ink = 0;
        let y = 208 / 2;
        for row in y..(y + 10).min(208) {
            for x in 120..176 {
                if surface.pixel(x as u32, row as u32)[3] > 0 {
                    ink += 1;
                }
            }
        }
        ink
    };
    let mut baseline = surface();
    let mut baseline_state = HudState::default();
    render_hud(
        &mut baseline,
        &pack,
        &ChromeFrame {
            snapshot: &snapshot,
            level_map: map.as_deref(),
            wall_now: 0,
            letov_easter_egg: false,
        },
        &mut baseline_state,
    );
    let mut money_hud = surface();
    render_hud(
        &mut money_hud,
        &pack,
        &ChromeFrame {
            snapshot: &snapshot,
            level_map: map.as_deref(),
            wall_now: 0,
            letov_easter_egg: false,
        },
        &mut money_state,
    );
    save_png("hud-money-notification.png", &money_hud);
    assert!(
        money_region_ink(&money_hud) > money_region_ink(&baseline),
        "the notification inked the mid-height money region"
    );
    // The default measured FPS is the recovered boot value 30: paints 2..=30
    // keep drawing, paint 31 expires.
    for _ in 0..29 {
        let mut paint = surface();
        render_hud(
            &mut paint,
            &pack,
            &ChromeFrame {
                snapshot: &snapshot,
                level_map: map.as_deref(),
                wall_now: 0,
                letov_easter_egg: false,
            },
            &mut money_state,
        );
        assert!(
            money_region_ink(&paint) > money_region_ink(&baseline),
            "the notification survives the recovered paint count"
        );
    }
    let mut expiry = surface();
    render_hud(
        &mut expiry,
        &pack,
        &ChromeFrame {
            snapshot: &snapshot,
            level_map: map.as_deref(),
            wall_now: 0,
            letov_easter_egg: false,
        },
        &mut money_state,
    );
    assert_eq!(
        money_region_ink(&expiry),
        money_region_ink(&baseline),
        "paint 31 > fps 30 expires the notification"
    );
}

#[test]
fn real_jar_full_screen_modes_draw_the_recovered_screens() {
    let Some(jar) = jar_bytes() else {
        return;
    };
    let content = Arc::new(ContentDatabase::import_jar(&jar).unwrap());
    let pack = ChromePack::from_content(&content).unwrap();
    let mut session = GameSession::new(Arc::clone(&content), GameConfig::default()).unwrap();
    session
        .load_level(&LevelId::new("levels/l0").unwrap())
        .unwrap();
    session
        .advance(16, vec![stalker_engine::InputCommand::DismissNarrative])
        .unwrap();
    let mut snapshot = session.snapshot();
    let mut state = HudState::default();

    // Death screen: full black with the recovered centered text.
    snapshot.gameplay.as_mut().unwrap().mode = stalker_engine::PlayMode::Death;
    let mut death = surface();
    render_hud(
        &mut death,
        &pack,
        &ChromeFrame {
            snapshot: &snapshot,
            level_map: None,
            wall_now: 0,
            letov_easter_egg: false,
        },
        &mut state,
    );
    save_png("hud-death.png", &death);
    assert_eq!(
        death.pixel(2, 2),
        [0, 0, 0, 255],
        "death screen fills black"
    );
    let ink = inked_pixels(&death);
    assert_eq!(
        ink,
        (176 * 208) as usize,
        "full-screen mode covers the canvas"
    );
    let mut text_ink = 0;
    for y in 100..118 {
        for x in 40..140 {
            let pixel = death.pixel(x, y);
            if pixel != [0, 0, 0, 255] && pixel[3] > 0 {
                text_ink += 1;
            }
        }
    }
    assert!(text_ink > 50, "death text ink: {text_ink}");

    // Loading screen.
    snapshot.gameplay.as_mut().unwrap().mode = stalker_engine::PlayMode::LoadLocation;
    let mut loading = surface();
    render_hud(
        &mut loading,
        &pack,
        &ChromeFrame {
            snapshot: &snapshot,
            level_map: None,
            wall_now: 0,
            letov_easter_egg: false,
        },
        &mut state,
    );
    save_png("hud-loading.png", &loading);
    let mut loading_ink = 0;
    for y in 90..114 {
        for x in 50..130 {
            let pixel = loading.pixel(x, y);
            if pixel != [0, 0, 0, 255] && pixel[3] > 0 {
                loading_ink += 1;
            }
        }
    }
    assert!(loading_ink > 30, "loading text ink: {loading_ink}");
}

/// The menu slide is a partial repaint over a retained canvas.
///
/// `renderForward` / `renderBackward` clip to the label strip and redraw only
/// the menu image and the two sliding labels inside it; every other pixel is
/// whatever the previous paint left on the device's canvas. The shared
/// surface is cleared once per host frame instead, so the slide has to
/// restore that retained background itself — otherwise everything outside the
/// strip goes transparent mid-slide and whatever the host composites under
/// the chrome shows through.
#[test]
fn real_jar_menu_slide_keeps_the_retained_background() {
    let Some(jar) = jar_bytes() else {
        return;
    };
    let content = Arc::new(ContentDatabase::import_jar(&jar).unwrap());
    let pack = ChromePack::from_content(&content).unwrap();

    let mut menu = MainMenuChrome::new();
    let mut stable = surface();
    menu.render(&mut stable, &pack, false);
    // One step of the recovered slide, painted onto a freshly cleared frame
    // exactly as a host frame delivers it.
    menu.move_next(false);
    let mut sliding = surface();
    menu.render(&mut sliding, &pack, false);
    save_png("menu-sliding.png", &sliding);

    // The strip is the only band the recovered slide repaints.
    let strip_top = (208 - (15 + 1 + 3)) as u32;
    let mut outside_differs = 0;
    let mut strip_differs = 0;
    for y in 0..208u32 {
        for x in 0..176u32 {
            if stable.pixel(x, y) != sliding.pixel(x, y) {
                if y >= strip_top {
                    strip_differs += 1;
                } else {
                    outside_differs += 1;
                }
            }
        }
    }
    assert_eq!(
        outside_differs, 0,
        "the retained menu background survives the slide"
    );
    assert!(
        strip_differs > 0,
        "the label strip repaints during the slide"
    );
    assert_eq!(
        inked_pixels(&sliding),
        (176 * 208) as usize,
        "the sliding frame still covers the canvas"
    );
}

#[test]
fn real_jar_menu_and_narrative_draw_the_recovered_frames() {
    let Some(jar) = jar_bytes() else {
        return;
    };
    let content = Arc::new(ContentDatabase::import_jar(&jar).unwrap());
    let pack = ChromePack::from_content(&content).unwrap();

    // The stable main menu: i2.png centered plus the selected label at the
    // recovered baseline.
    let mut menu = MainMenuChrome::new();
    let mut frame = surface();
    menu.render(&mut frame, &pack, false);
    save_png("menu-stable.png", &frame);
    assert_eq!(
        inked_pixels(&frame),
        (176 * 208) as usize,
        "menu fills the canvas"
    );
    let mut label_ink = 0;
    for y in 190..208 {
        for x in 0..176 {
            let pixel = frame.pixel(x, y);
            if pixel[3] > 0 && pixel != [0, 0, 0, 255] {
                label_ink += 1;
            }
        }
    }
    assert!(label_ink > 40, "menu label band ink: {label_ink}");

    // The play flow boots on the recovered ENABLE_SOUND confirmation: the
    // dialog frame with the centered question and the NO/YES soft keys.
    let mut chrome = PlayChrome::new();
    let mut dialogue = stalker_present::hud::DialogueChromeState::default();
    assert!(matches!(chrome.screen, ChromeScreen::SoundConfirm));
    let mut confirm_frame = surface();
    assert!(chrome.render_overlay(&mut confirm_frame, &pack, None, 10_000));
    save_png("sound-confirm.png", &confirm_frame);
    let mut question_ink = 0;
    for y in 45..170 {
        for x in 35..141 {
            let pixel = confirm_frame.pixel(x, y);
            if pixel[3] > 0 && pixel != [0, 0, 0, 255] {
                question_ink += 1;
            }
        }
    }
    assert!(question_ink > 50, "confirm question ink: {question_ink}");

    // "Yes" opens the menu; the recovered settings screen sits two rows
    // down and draws its labels with the on/off glyphs right-aligned. Move
    // past the leading Fullscreen action to exercise the recovered Sound row.
    chrome.handle_input(ChromeInput::SoftRight, None, None, &mut dialogue, 10_000);
    chrome.handle_input(ChromeInput::Right, None, None, &mut dialogue, 10_000);
    assert!(chrome
        .handle_input(ChromeInput::Fire, None, None, &mut dialogue, 10_000)
        .is_empty());
    assert!(matches!(chrome.screen, ChromeScreen::Settings(_)));
    chrome.handle_input(ChromeInput::Down, None, None, &mut dialogue, 10_000);
    let mut settings_frame = surface();
    assert!(chrome.render_overlay(&mut settings_frame, &pack, None, 10_050));
    save_png("settings-on.png", &settings_frame);
    let value_region_ink = |frame: &Surface| {
        let mut ink = 0;
        for y in 45..85 {
            for x in 100..141 {
                let pixel = frame.pixel(x, y);
                if pixel[3] > 0 && pixel != [0, 0, 0, 255] {
                    ink += 1;
                }
            }
        }
        ink
    };
    let on_ink = value_region_ink(&settings_frame);
    assert!(on_ink > 10, "settings value glyph ink: {on_ink}");
    // Toggling the sound row redraws the value glyph (ON -> OFF).
    let actions = chrome.handle_input(ChromeInput::Fire, None, None, &mut dialogue, 10_050);
    assert_eq!(
        actions,
        vec![stalker_present::screens::ChromeAction::ApplySettings {
            sound: false,
            vibration: true,
            aim_assist: false,
            auto_reload: false,
            recoil: true,
            auto_pickup: false,
        }]
    );
    let mut toggled_frame = surface();
    assert!(chrome.render_overlay(&mut toggled_frame, &pack, None, 10_050));
    save_png("settings-off.png", &toggled_frame);
    assert_ne!(
        settings_frame.rgba(),
        toggled_frame.rgba(),
        "the toggled value redraws"
    );
    // Toggle back on and leave through the recovered save route. The record
    // carries whatever language the row is on rather than a language named
    // here: which one a fresh profile opens in is a decision `stalker-content`
    // owns and `locale_switch` gates, and restating it here would only give it
    // a second owner to drift from.
    chrome.handle_input(ChromeInput::Fire, None, None, &mut dialogue, 10_050);
    let chosen_locale = chrome.locale().to_owned();
    let actions = chrome.handle_input(ChromeInput::SoftLeft, None, None, &mut dialogue, 10_050);
    assert_eq!(
        actions,
        vec![stalker_present::screens::ChromeAction::PersistSettings {
            sound: true,
            vibration: true,
            aim_assist: false,
            auto_reload: false,
            recoil: true,
            auto_pickup: false,
            locale: chosen_locale
        }]
    );
    let ChromeScreen::MainMenu(menu) = &chrome.screen else {
        panic!("settings did not return to the menu");
    };
    assert_eq!(
        menu.selected_action(false),
        MenuEntryAction::Settings,
        "the returning menu keeps the row that opened settings"
    );

    // Move back to "New game" and fire to enter the narrative, whose frame
    // draws the CONTENT_FRAME composite and the wrapped intro text.
    chrome.handle_input(ChromeInput::Left, None, None, &mut dialogue, 10_000);
    let actions = chrome.handle_input(ChromeInput::Fire, None, None, &mut dialogue, 10_000);
    assert_eq!(
        actions,
        vec![stalker_present::screens::ChromeAction::StartNewGame]
    );
    assert!(matches!(chrome.screen, ChromeScreen::Narrative(_)));
    let mut narrative_frame = surface();
    let done = chrome.render_overlay(&mut narrative_frame, &pack, None, 10_100);
    assert!(done, "the narrative frame is an overlay");
    save_png("narrative.png", &narrative_frame);
    let mut text_ink = 0;
    for y in 45..175 {
        for x in 38..153 {
            let pixel = narrative_frame.pixel(x, y);
            if pixel[3] > 0 && pixel != [0, 0, 0, 255] {
                text_ink += 1;
            }
        }
    }
    assert!(text_ink > 200, "narrative text ink: {text_ink}");

    // Skipping with the right soft key sends the recovered dismissal to the
    // engine; the overlay follows the mode, not the key press.
    let actions = chrome.handle_input(ChromeInput::SoftRight, None, None, &mut dialogue, 10_200);
    assert_eq!(
        actions,
        vec![stalker_present::screens::ChromeAction::Engine(
            stalker_engine::InputCommand::DismissNarrative
        )]
    );
    assert!(matches!(chrome.screen, ChromeScreen::Narrative(_)));
}

/// `InformationScreen`, both reachable contexts.
///
/// Help (context 1) wraps text record 30 into the framed content area and
/// draws the scrollbar beside it; About (context 2) takes the credits arm
/// instead — eight centred lines from `creditsLineTextIds` — and returns
/// before the scrollbar. Up and down move the body one line each, bounded
/// asymmetrically.
#[test]
fn real_jar_information_screen_draws_help_and_the_credits() {
    let Some(jar) = jar_bytes() else {
        return;
    };
    let content = Arc::new(ContentDatabase::import_jar(&jar).unwrap());
    let pack = ChromePack::from_content(&content).unwrap();

    let mut help = stalker_present::screens::InformationChrome::open(
        stalker_present::screens::information_context::HELP,
    );
    let mut frame = surface();
    help.render(&mut frame, &pack);
    save_png("information-help.png", &frame);
    assert_eq!(
        inked_pixels(&frame),
        (176 * 208) as usize,
        "the framed screen covers the canvas"
    );
    let body_ink = |surface: &Surface| {
        let mut ink = 0;
        for y in 45..170u32 {
            for x in 35..156u32 {
                let pixel = surface.pixel(x, y);
                if pixel[3] > 0 && pixel != [0, 0, 0, 255] {
                    ink += 1;
                }
            }
        }
        ink
    };
    assert!(
        body_ink(&frame) > 200,
        "help body ink: {}",
        body_ink(&frame)
    );
    // `renderScrollbar` draws a 5-wide, 148-tall track at
    // contentX + contentWidth + 10 in the recovered grey 8421504.
    let track_x = (35 + 105 + 10) as u32;
    let grey = [
        (8_421_504u32 >> 16) as u8,
        (8_421_504u32 >> 8) as u8,
        8_421_504u32 as u8,
        255,
    ];
    let track_pixels = (0..208u32)
        .filter(|&y| frame.pixel(track_x, y) == grey)
        .count();
    assert!(
        track_pixels > 20,
        "the scrollbar track draws in the recovered grey ({track_pixels} pixels)"
    );

    // Up is refused while the body is already at the content top; down moves
    // it by one line of font 1.
    help.key_pressed(ChromeInput::Up, &pack);
    let mut unmoved = surface();
    help.render(&mut unmoved, &pack);
    assert_eq!(
        frame.rgba(),
        unmoved.rgba(),
        "up is refused at the top of the recovered body"
    );
    help.key_pressed(ChromeInput::Down, &pack);
    let mut down = surface();
    help.render(&mut down, &pack);
    save_png("information-help-scrolled.png", &down);
    assert_ne!(
        frame.rgba(),
        down.rgba(),
        "down moved the body by one {}-pixel line",
        pack.font(1).height()
    );

    // About: the credits arm, which never reaches the scrollbar.
    let mut about = stalker_present::screens::InformationChrome::open(
        stalker_present::screens::information_context::ABOUT,
    );
    let mut credits = surface();
    about.render(&mut credits, &pack);
    save_png("information-about.png", &credits);
    assert!(
        body_ink(&credits) > 150,
        "credits ink: {}",
        body_ink(&credits)
    );
    let credits_track = (0..208u32)
        .filter(|&y| credits.pixel(track_x, y) == grey)
        .count();
    assert_eq!(
        credits_track, 0,
        "the credits arm returns before renderScrollbar"
    );
}

/// A camp keeps its marker on the world map.
///
/// `GameState.isMapLocationAvailable` reads
/// `!closed && (repeatable || unlocked)`, and `commitMapTravelSelection`
/// makes exactly locations 1, 6 and 12 repeatable while closing every other
/// location behind the player. A rule that reads only the unlocked set is
/// therefore wrong precisely for the camps -- the places the player can
/// always go back to -- and the map loses their dots.
///
/// The marker is a sprite at a recovered position, so this counts ink in a
/// small box around that position rather than trusting a flag.
#[test]
fn real_jar_world_map_draws_a_repeatable_camp() {
    let Some(jar) = jar_bytes() else {
        return;
    };
    let content = Arc::new(ContentDatabase::import_jar(&jar).unwrap());
    let pack = ChromePack::from_content(&content).unwrap();
    let mut session = GameSession::new(Arc::clone(&content), GameConfig::default()).unwrap();
    session
        .load_level(&LevelId::new("levels/l0").unwrap())
        .unwrap();
    session
        .advance(16, vec![stalker_engine::InputCommand::DismissNarrative])
        .unwrap();
    let mut snapshot = session.snapshot();

    // The recovered camp: repeatable, never unlocked, not closed, and not
    // where the player is standing -- so only the repeatable arm can draw it.
    let camp = stalker_engine::locations::location_name(1);
    snapshot.unlocked_locations.remove(&camp);
    snapshot.closed_locations.remove(&camp);
    snapshot.repeatable_locations.insert(camp.clone());
    let gameplay = snapshot.gameplay.as_mut().unwrap();
    gameplay.mode = stalker_engine::PlayMode::WorldMap;
    gameplay.current_location = 0;

    let mut state = HudState::default();
    let mut with_camp = surface();
    render_hud(
        &mut with_camp,
        &pack,
        &ChromeFrame {
            snapshot: &snapshot,
            level_map: None,
            wall_now: 0,
            letov_easter_egg: false,
        },
        &mut state,
    );

    // The same frame with the camp neither repeatable nor unlocked: the
    // marker must disappear, which is what proves the count above is the
    // marker and not the map behind it.
    snapshot.repeatable_locations.remove(&camp);
    let mut without_camp = surface();
    let mut state = HudState::default();
    render_hud(
        &mut without_camp,
        &pack,
        &ChromeFrame {
            snapshot: &snapshot,
            level_map: None,
            wall_now: 0,
            letov_easter_egg: false,
        },
        &mut state,
    );

    // The map image already fills that box, so counting lit pixels measures
    // the map rather than the marker. What separates the two frames is the
    // marker itself, so compare them.
    let differing_near_camp = {
        let (x, y) = stalker_present::hud::map_location_position(&pack, 1);
        let width = FAITHFUL_LOGICAL_WIDTH as i32;
        let height = FAITHFUL_LOGICAL_HEIGHT as i32;
        let with = with_camp.rgba();
        let without = without_camp.rgba();
        let mut differing = 0;
        for row in (y - 6).max(0)..(y + 6).min(height) {
            for column in (x - 6).max(0)..(x + 6).min(width) {
                let index = ((row * width) + column) as usize * 4;
                if with[index..index + 4] != without[index..index + 4] {
                    differing += 1;
                }
            }
        }
        differing
    };
    assert!(
        differing_near_camp > 0,
        "the repeatable camp draws no marker: the frame with it repeatable is \
         identical to the frame without, around its recovered position"
    );
}

/// The retired Whistler's camp dismissal is runtime-authored: with a
/// language tree it draws through the active face; a raw research archive
/// has no words for it and paints no title line, exactly like the key-hint
/// supplement above. The speaker name still comes from the recovered slot
/// either way.
#[test]
fn the_camp_dismissal_draws_the_localized_line() {
    let Some(jar) = jar_bytes() else {
        return;
    };
    let content = Arc::new(ContentDatabase::import_jar(&jar).unwrap());
    let languages = AuthoredLanguages::shipped().unwrap();
    let localized_pack = ChromePack::load(
        &|name| content.asset(name).map(|asset| asset.bytes().to_vec()),
        languages.set().clone(),
    )
    .unwrap();
    let raw_pack = ChromePack::from_content(&content).unwrap();

    let mut session = GameSession::new(Arc::clone(&content), GameConfig::default()).unwrap();
    session
        .load_level(&LevelId::new("levels/l1").unwrap())
        .unwrap();
    session
        .advance(16, [InputCommand::DismissNarrative])
        .unwrap();
    session
        .start_dialogue(&DialogueId::new("whistler-camp").unwrap(), 0)
        .unwrap();
    let mut snapshot = session.snapshot();
    snapshot.gameplay.as_mut().unwrap().mode = PlayMode::Dialogue;

    let render = |pack: &ChromePack| {
        let mut output = surface();
        render_hud(
            &mut output,
            pack,
            &ChromeFrame {
                snapshot: &snapshot,
                level_map: None,
                wall_now: 0,
                letov_easter_egg: false,
            },
            &mut HudState::default(),
        );
        output
    };
    let localized = render(&localized_pack);
    let raw = render(&raw_pack);
    // The dialogue panel furniture inks both renders identically; the
    // difference inside the title band is exactly the localized glyph run
    // the raw archive cannot word.
    let line_height = localized_pack.font(0).height() as u32;
    let changed_title_pixels = ((12 + line_height)..78)
        .flat_map(|y| (10..160).map(move |x| (x, y)))
        .filter(|&(x, y)| localized.pixel(x, y) != raw.pixel(x, y))
        .count();
    assert!(
        changed_title_pixels > 10,
        "the localized dismissal must ink the title band: {changed_title_pixels} changed pixels"
    );
}

/// The paused world draws its localized title in the recovered amber
/// highlight face, centered. Without a language tree the recovered silence
/// is kept.
#[test]
fn the_paused_world_draws_a_localized_amber_title() {
    let Some(jar) = jar_bytes() else {
        return;
    };
    let content = Arc::new(ContentDatabase::import_jar(&jar).unwrap());
    let languages = AuthoredLanguages::shipped().unwrap();
    let localized = ChromePack::load(
        &|name| content.asset(name).map(|asset| asset.bytes().to_vec()),
        languages.set().clone(),
    )
    .unwrap();
    let raw = ChromePack::from_content(&content).unwrap();

    let mut session = GameSession::new(Arc::clone(&content), GameConfig::default()).unwrap();
    session
        .load_level(&LevelId::new("levels/l0").unwrap())
        .unwrap();
    session
        .advance(16, [InputCommand::DismissNarrative])
        .unwrap();
    let running = session.snapshot();
    let mut paused = running.clone();
    paused.paused = true;

    let render = |pack: &ChromePack, snapshot: &stalker_engine::GameSnapshot| {
        let mut output = surface();
        render_hud(
            &mut output,
            pack,
            &ChromeFrame {
                snapshot,
                level_map: None,
                wall_now: 0,
                letov_easter_egg: false,
            },
            &mut HudState::default(),
        );
        output
    };

    // The title is the only difference between a running and a paused frame,
    // and every pixel it adds is the recovered highlight amber.
    let before = render(&localized, &running);
    let after = render(&localized, &paused);
    let amber = [0xee, 0x9d, 0x31, 0xff];
    let mut added = 0;
    let mut columns = Vec::new();
    for y in 0..FAITHFUL_LOGICAL_HEIGHT {
        for x in 0..FAITHFUL_LOGICAL_WIDTH {
            if before.pixel(x, y) == after.pixel(x, y) {
                continue;
            }
            assert_eq!(after.pixel(x, y), amber, "the title paints the amber face");
            added += 1;
            columns.push(x);
        }
    }
    assert!(
        added > 10,
        "the paused title inks the screen: {added} pixels"
    );
    let left = *columns.iter().min().unwrap();
    let right = *columns.iter().max().unwrap();
    let center = (left + right) / 2;
    assert!(
        center.abs_diff(FAITHFUL_LOGICAL_WIDTH / 2) <= 3,
        "the title is centered: spans {left}..={right}"
    );

    // A raw research archive has no word for it and keeps drawing nothing.
    assert_eq!(
        render(&raw, &running).rgba(),
        render(&raw, &paused).rgba(),
        "content without a language tree keeps the recovered silence"
    );
}
