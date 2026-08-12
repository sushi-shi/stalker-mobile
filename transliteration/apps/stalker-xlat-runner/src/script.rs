//! Driving a shared route script into the ported game.
//!
//! The scripts in `tools/transliteration/java-me/routes` are read by three consumers: this
//! module, `tools/transliteration/java-me/HeadlessCapture.java` (which drives FreeJ2ME-Plus),
//! and `tools/transliteration/compare_java_me_frames.py` (which pairs the resulting frames by
//! label). Feeding the *same keystrokes* into both runtimes is what makes the
//! comparison a comparison of behaviour rather than of two hand-matched runs --
//! and it exercises the input path, which seeding a save into both would not.
//!
//! Two units, both used
//! --------------------
//!
//! A command carries a millisecond duration *and* a frame count, and this side
//! needs both. The frame count is how many times the loop runs;
//! `GameState.handleGameplayInput` calls `World.rotateAim*` once per rendered
//! frame while a key is held, so a held key turns the camera by an amount that
//! depends on it. The emulator runs unlocked at roughly 330 fps, so an
//! intermediate aim is a different angle on each side and only a pose that has
//! *saturated* against `clampAimYaw`/`clampAimPitch` -- or been taken over by
//! `acquireEnemyAim` -- is comparable.
//!
//! The **milliseconds** are the simulation clock. A capture runs on a
//! [`stalker_platform::VirtualClock`] advanced by exactly the durations in the
//! route, spread evenly over that step's frames, so the port's
//! `World.simulationTimeMillis` follows the same timeline the emulator's wall
//! clock did. Without this a capture is not reproducible at all: everything
//! `updateClocks` feeds -- the 200 ms input acceleration, the 1000 ms weapon
//! switch and reload, the 300 ms aim snap, the 500 ms damage overlay -- would
//! depend on how fast the machine rasterised the previous frame, and a route
//! that fires a shot would pass or fail with the load average.
//!
//! Unknown `key=value` tokens are ignored rather than rejected, because the file
//! is shared and each consumer takes only the tokens it needs.

use std::path::Path;

use crate::input::HostKey;
use crate::session::Session;
use stalker_game_xlat::world_mode::WorldMode;

/// One script command, already resolved to this side's units.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Advance `frames` frames and `millis` of simulation time with no input
    /// change.
    Wait { frames: u32, millis: i64 },
    /// Press, hold for `frames`/`millis`, release, then settle for `settle`
    /// frames and `settle_millis`.
    Tap {
        key: HostKey,
        frames: u32,
        millis: i64,
        settle: u32,
        settle_millis: i64,
    },
    /// Press and leave pressed, then advance `frames` frames and `millis`.
    Hold {
        key: HostKey,
        frames: u32,
        millis: i64,
    },
    /// Release, then advance `frames` frames and `millis`.
    Release {
        key: HostKey,
        frames: u32,
        millis: i64,
    },
    /// Render a frame and capture it under this label.
    Shot { label: String },
    /// A line the script prints for the log.
    Echo { text: String },
    /// Seed the retail game's sole `PlatformUtil.random` object.
    SeedRandom { seed: i64 },
    /// Reference-emulator pacing; the deterministic Rust runner is already
    /// frame-counted, so this is intentionally a no-op here.
    ReferenceFps { frames_per_second: u32 },
    /// A route checkpoint over player-visible world state. These assertions
    /// keep a capture label from being accepted after an earlier input was
    /// dropped and the runtime never reached the state the label describes.
    ExpectState {
        location: Option<i32>,
        section: Option<i8>,
        mode: Option<WorldMode>,
        map: Option<bool>,
        health: Option<i16>,
        money: Option<i16>,
        inventory_count: Option<i16>,
        /// An item ID that must occur in the five quest/key slots.
        quest_item: Option<i16>,
        defeated: Option<usize>,
        random_state: Option<i64>,
    },
    /// `Application.resumeGameplay`, entered directly.
    ///
    /// A retained diagnostic directive for focused routes. The checked Java ME
    /// frame matrix no longer uses it: every world route now traverses the real
    /// startup, NEW GAME, loading and narrative path.
    EnterGameplay,
}

/// The route files' key names, which are MIDP's rather than a desktop's.
///
/// `SOFT1` is the **left** soft key and `SOFT2` the right; the game draws their
/// labels in the bottom-left and bottom-right of the canvas respectively. They
/// reach the device codes through [`crate::input::device_key_code`], so this
/// host and the emulator deliver the same `keyPressed` argument.
pub fn key_of(name: &str) -> Option<HostKey> {
    Some(match name {
        "UP" => HostKey::Up,
        "DOWN" => HostKey::Down,
        "LEFT" => HostKey::Left,
        "RIGHT" => HostKey::Right,
        "FIRE" => HostKey::Enter,
        "SOFT1" => HostKey::Backspace,
        "SOFT2" => HostKey::Escape,
        "STAR" => HostKey::Star,
        "POUND" => HostKey::Hash,
        other => {
            let digit = other.strip_prefix("NUM")?;
            HostKey::Digit(digit.parse::<u8>().ok()?)
        }
    })
}

fn named<'a>(tokens: &[&'a str], key: &str) -> Option<&'a str> {
    tokens.iter().find_map(|token| {
        token
            .strip_prefix(key)
            .and_then(|rest| rest.strip_prefix('='))
    })
}

fn count(tokens: &[&str], key: &str, fallback: u32) -> Result<u32, String> {
    match named(tokens, key) {
        None => Ok(fallback),
        Some(value) => value
            .parse()
            .map_err(|_| format!("{key}={value} is not a frame count")),
    }
}

fn optional_value<T: std::str::FromStr>(tokens: &[&str], key: &str) -> Result<Option<T>, String> {
    named(tokens, key)
        .map(|value| {
            value
                .parse()
                .map_err(|_| format!("{key}={value} has an invalid value"))
        })
        .transpose()
}

fn world_mode_of(name: &str) -> Option<WorldMode> {
    Some(match name.to_ascii_uppercase().as_str() {
        "LOAD_REQUESTED" => WorldMode::LoadRequested,
        "LOAD_LOCATION" => WorldMode::LoadLocation,
        "SUBLEVEL_CONNECTION" => WorldMode::SublevelConnection,
        "PLAYING" => WorldMode::Playing,
        "LEGACY_LOAD_ALIAS" => WorldMode::LegacyLoadAlias,
        "DEATH" => WorldMode::Death,
        "WORLD_MAP" => WorldMode::WorldMap,
        "DIALOGUE" => WorldMode::Dialogue,
        "ENDING" => WorldMode::Ending,
        "FINALIZE_SUBLEVEL_CONNECTION" => WorldMode::FinalizeSublevelConnection,
        "OPENING_NARRATIVE" => WorldMode::OpeningNarrative,
        _ => return None,
    })
}

/// A duration, resolved the way `HeadlessCapture.Command.millis` resolves it:
/// the named token if present, else the positional at `index`, else `fallback`.
///
/// Both drivers must read the same number out of the same line, so this mirrors
/// that precedence exactly rather than inventing one.
fn millis(
    tokens: &[&str],
    positional: &[&str],
    key: &str,
    index: usize,
    fallback: i64,
) -> Result<i64, String> {
    if let Some(value) = named(tokens, key) {
        return value
            .parse()
            .map_err(|_| format!("{key}={value} is not a duration"));
    }
    match positional.get(index) {
        None => Ok(fallback),
        Some(value) => value
            .parse()
            .map_err(|_| format!("{value} is not a duration")),
    }
}

/// Reads a route file.
///
/// A verb this module does not know is an **error**, not a skipped line: a
/// route that silently loses a keystroke would produce a frame from a state
/// nobody asked for, and the comparison would blame the renderer.
pub fn parse(text: &str) -> Result<Vec<Step>, String> {
    let mut steps = Vec::new();
    for (number, raw) in text.lines().enumerate() {
        let line = raw.trim();
        // `#!` marks a directive for the consumers that are not the emulator.
        // FreeJ2ME's driver sees an ordinary comment; this host acts on it. One
        // shared file, no per-consumer copies.
        if let Some(directive) = line.strip_prefix("#!") {
            if directive.trim() == "port-skip-to-gameplay" {
                // Drop a route's prefix and enter through the device's own
                // `Application.resumeGameplay` assignment. This remains useful
                // for focused diagnostics; checked reference routes should use
                // the complete executable path.
                //
                // The **settle of the last dropped step is kept**, because it is
                // the only part of the preamble the device spends in `PLAYING`:
                // the narrative freezes the simulation clock (`updateWorld` is
                // not called for `OPENING_NARRATIVE` at all), and the soft key
                // that ends it is the step whose settle runs with the world
                // live. Dropping it too would put this host in the world at
                // simulation time zero, with `resetForNewGame`'s weapon switch
                // still animating and `fireWeapon` refusing every shot -- a
                // state the device is never in when the player first sees the
                // level.
                let resume = match steps.last() {
                    Some(Step::Tap {
                        settle,
                        settle_millis,
                        ..
                    }) => Some((*settle, *settle_millis)),
                    _ => None,
                };
                steps.clear();
                steps.push(Step::EnterGameplay);
                if let Some((frames, millis)) = resume {
                    steps.push(Step::Wait { frames, millis });
                }
            }
            continue;
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let at = |message: String| format!("line {}: {message}", number + 1);
        if let Some(rest) = line.strip_prefix("echo") {
            steps.push(Step::Echo {
                text: rest.trim().to_string(),
            });
            continue;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        let positional: Vec<&str> = tokens
            .iter()
            .skip(1)
            .copied()
            .filter(|token| !token.contains('='))
            .collect();
        let step = match tokens[0] {
            "seed" => Step::SeedRandom {
                seed: positional
                    .first()
                    .ok_or_else(|| at("seed needs an integer".to_string()))?
                    .parse()
                    .map_err(|_| at("seed needs an integer".to_string()))?,
            },
            "fps" => Step::ReferenceFps {
                frames_per_second: positional
                    .first()
                    .ok_or_else(|| at("fps needs a positive integer".to_string()))?
                    .parse()
                    .map_err(|_| at("fps needs a positive integer".to_string()))?,
            },
            "expect" => Step::ExpectState {
                location: optional_value(&tokens, "location").map_err(&at)?,
                section: optional_value(&tokens, "section").map_err(&at)?,
                mode: named(&tokens, "mode")
                    .map(|value| {
                        world_mode_of(value).ok_or_else(|| format!("unknown world mode {value}"))
                    })
                    .transpose()
                    .map_err(&at)?,
                map: optional_value(&tokens, "map").map_err(&at)?,
                health: optional_value(&tokens, "health").map_err(&at)?,
                money: optional_value(&tokens, "money").map_err(&at)?,
                inventory_count: optional_value(&tokens, "inventory").map_err(&at)?,
                quest_item: optional_value(&tokens, "quest").map_err(&at)?,
                defeated: optional_value(&tokens, "defeated").map_err(&at)?,
                random_state: optional_value(&tokens, "random").map_err(&at)?,
            },
            "wait" => Step::Wait {
                frames: count(&tokens, "frames", 1).map_err(&at)?,
                millis: millis(&tokens, &positional, "ms", 0, 0).map_err(&at)?,
            },
            "shot" => Step::Shot {
                label: positional
                    .first()
                    .ok_or_else(|| at("shot needs a label".to_string()))?
                    .to_string(),
            },
            verb @ ("tap" | "hold" | "release" | "down" | "up") => {
                let name = positional
                    .first()
                    .ok_or_else(|| at(format!("{verb} needs a key")))?;
                let key = key_of(&name.to_uppercase())
                    .ok_or_else(|| at(format!("unknown key {name}")))?;
                match verb {
                    "tap" => Step::Tap {
                        key,
                        frames: count(&tokens, "frames", 1).map_err(&at)?,
                        millis: millis(&tokens, &positional, "ms", 1, 60).map_err(&at)?,
                        settle: count(&tokens, "settle_frames", 1).map_err(&at)?,
                        settle_millis: millis(&tokens, &positional, "settle", 2, 200)
                            .map_err(&at)?,
                    },
                    "hold" | "down" => Step::Hold {
                        key,
                        frames: count(&tokens, "frames", 1).map_err(&at)?,
                        millis: millis(&tokens, &positional, "ms", 1, 0).map_err(&at)?,
                    },
                    _ => Step::Release {
                        key,
                        frames: count(&tokens, "frames", 1).map_err(&at)?,
                        millis: millis(&tokens, &positional, "ms", 1, 0).map_err(&at)?,
                    },
                }
            }
            other => return Err(at(format!("unknown script command {other}"))),
        };
        steps.push(step);
    }
    Ok(steps)
}

/// What the port was showing when a frame was captured.
///
/// Recorded beside every frame because a structural mismatch has two very
/// different causes -- the renderer drew the right state wrongly, or the router
/// installed a different state entirely -- and a picture alone does not
/// distinguish them.
#[derive(Debug, Clone)]
pub struct ShotRecord {
    pub label: String,
    pub frames: u64,
    /// `World.simulationTimeMillis` when the frame was captured. The route's
    /// declared durations drive it, so two runs of the same route agree.
    pub simulation_millis: i64,
    pub screen: String,
    pub hud_branch: String,
    pub triangles: usize,
    pub sprites: usize,
    pub digest: u64,
    pub camera: String,
    pub location: i32,
    pub section: i8,
    pub mode: WorldMode,
    pub map_available: bool,
    pub health: i16,
    pub money: i16,
    pub inventory_count: i16,
    pub defeated: usize,
    pub active_enemy: i8,
    pub aimed_enemy: i8,
    pub damage_window: bool,
    pub damage_applied: bool,
    pub hostile_target: bool,
    pub enemy_runtime: String,
    pub random_state: i64,
}

/// Writes the finished device framebuffer as a PNG at its true canvas size.
pub fn write_frame(session: &Session, path: &Path) -> Result<(), String> {
    let canvas = session.canvas();
    let mut rgba = Vec::with_capacity(session.pixels().len() * 4);
    for pixel in session.pixels() {
        rgba.push(((pixel >> 16) & 0xFF) as u8);
        rgba.push(((pixel >> 8) & 0xFF) as u8);
        rgba.push((pixel & 0xFF) as u8);
        rgba.push(((pixel >> 24) & 0xFF) as u8);
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("{}: {error}", parent.display()))?;
    }
    let buffer = image::RgbaImage::from_raw(canvas.width, canvas.height, rgba)
        .ok_or_else(|| "the frame is not the canvas size".to_string())?;
    buffer
        .save(path)
        .map_err(|error| format!("{}: {error}", path.display()))
}

/// Runs a route, writing one PNG per `shot` into `out`.
pub fn run(session: &mut Session, steps: &[Step], out: &Path) -> Result<Vec<ShotRecord>, String> {
    let mut records = Vec::new();
    let mut frames: u64 = 0;
    /// Runs `count` frames while spending `millis` of simulation time across
    /// them.
    ///
    /// The remainder goes on the **last** frame rather than the first, so a
    /// one-frame step spends its whole budget and a many-frame step spends an
    /// even share. A step with no frames still spends its time, which is what a
    /// `settle_frames=0` would mean on the emulator's side.
    fn advance(session: &mut Session, frames: &mut u64, count: u32, millis: i64) {
        if count == 0 {
            session.advance_clock(millis);
            return;
        }
        let share = millis / count as i64;
        for index in 0..count {
            let step = if index + 1 == count {
                millis - share * (count as i64 - 1)
            } else {
                share
            };
            session.advance_clock(step);
            session.frame();
            *frames += 1;
        }
    }
    for step in steps {
        match step {
            Step::Wait {
                frames: count,
                millis,
            } => advance(session, &mut frames, *count, *millis),
            Step::Tap {
                key,
                frames: held,
                millis,
                settle,
                settle_millis,
            } => {
                session.set_key(*key, true);
                advance(session, &mut frames, *held, *millis);
                session.set_key(*key, false);
                advance(session, &mut frames, *settle, *settle_millis);
            }
            Step::Hold {
                key,
                frames: count,
                millis,
            } => {
                session.set_key(*key, true);
                advance(session, &mut frames, *count, *millis);
            }
            Step::Release {
                key,
                frames: count,
                millis,
            } => {
                session.set_key(*key, false);
                advance(session, &mut frames, *count, *millis);
            }
            Step::Echo { text } => eprintln!("[script] {text} (frames={frames})"),
            Step::SeedRandom { seed } => session.seed_game_random(*seed),
            Step::ReferenceFps { frames_per_second } => {
                if *frames_per_second == 0 {
                    return Err("fps must be positive".to_string());
                }
            }
            Step::ExpectState {
                location,
                section,
                mode,
                map,
                health,
                money,
                inventory_count,
                quest_item,
                defeated,
                random_state,
            } => {
                let world = session.world();
                let actual_defeated = usize::try_from(world.current_sublevel_id)
                    .ok()
                    .and_then(|index| world.enemy_defeated_by_sublevel.get(index))
                    .map(|entries| entries.iter().filter(|entry| **entry).count())
                    .unwrap_or(0);
                let mismatch = location.is_some_and(|value| value != world.current_location_id)
                    || section.is_some_and(|value| value != world.current_sublevel_id)
                    || mode.is_some_and(|value| value != world.world_mode)
                    || map.is_some_and(|value| {
                        value != session.runtime().game_state.fields.map_available
                    })
                    || health
                        .is_some_and(|value| value != session.runtime().game_state.current_health)
                    || money.is_some_and(|value| {
                        value != session.runtime().game_state.fields.money_balance
                    })
                    || inventory_count.is_some_and(|value| {
                        value != session.runtime().game_state.fields.inventory_item_count
                    })
                    || quest_item.is_some_and(|value| {
                        !session
                            .runtime()
                            .game_state
                            .fields
                            .quest_item_ids
                            .contains(&value)
                    })
                    || defeated.is_some_and(|value| value != actual_defeated)
                    || random_state.is_some_and(|value| value != session.game_random_state());
                if mismatch {
                    return Err(format!(
                        "state assertion failed: location={} section={} mode={:?} map={} health={} money={} inventory={} quest={:?} defeated={actual_defeated} random={}",
                        world.current_location_id,
                        world.current_sublevel_id,
                        world.world_mode,
                        session.runtime().game_state.fields.map_available,
                        session.runtime().game_state.current_health,
                        session.runtime().game_state.fields.money_balance,
                        session.runtime().game_state.fields.inventory_item_count,
                        session.runtime().game_state.fields.quest_item_ids,
                        session.game_random_state(),
                    ));
                }
            }
            Step::EnterGameplay => session.enter_gameplay_at(0),
            Step::Shot { label } => {
                let outcome = session
                    .last_outcome
                    .as_ref()
                    .ok_or_else(|| format!("shot {label} requested before the first frame"))?
                    .clone();
                write_frame(session, &out.join(format!("{label}.png")))?;
                let geometry = session.geometry_report();
                let world = session.world();
                let defeated = usize::try_from(world.current_sublevel_id)
                    .ok()
                    .and_then(|index| world.enemy_defeated_by_sublevel.get(index))
                    .map(|entries| entries.iter().filter(|entry| **entry).count())
                    .unwrap_or(0);
                let enemy_count = usize::try_from(world.current_sublevel_id)
                    .ok()
                    .and_then(|index| world.enemy_count_by_sublevel.get(index))
                    .copied()
                    .unwrap_or(0)
                    .max(0) as usize;
                let enemy_runtime = (0..enemy_count)
                    .map(|index| {
                        format!(
                            "{index}:{}/{}/{}/{}/{}/{}",
                            world.enemy_movement_cycle_ends_at_millis[index] as i64
                                - world.simulation_time_millis,
                            world.enemy_movement_direction[index],
                            world.enemy_yaw_degrees[index],
                            world.enemy_min_pitch_degrees[index],
                            world.enemy_max_pitch_degrees[index],
                            world.enemy_inside_aim_bounds[index],
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(";");
                records.push(ShotRecord {
                    label: label.clone(),
                    frames,
                    simulation_millis: session.simulation_time_millis(),
                    screen: match session.active_screen() {
                        Some(screen) => format!("{screen:?}"),
                        None => "none".to_string(),
                    },
                    hud_branch: match session.runtime().hud.last_render_branch {
                        Some(branch) => format!("{branch:?}"),
                        None => "none".to_string(),
                    },
                    triangles: geometry.triangles(),
                    sprites: geometry.sprites,
                    digest: outcome.digest,
                    camera: session.camera_report(),
                    location: world.current_location_id,
                    section: world.current_sublevel_id,
                    mode: world.world_mode,
                    map_available: session.runtime().game_state.fields.map_available,
                    health: session.runtime().game_state.current_health,
                    money: session.runtime().game_state.fields.money_balance,
                    inventory_count: session.runtime().game_state.fields.inventory_item_count,
                    defeated,
                    active_enemy: world.active_enemy_index,
                    aimed_enemy: world.aimed_enemy_index,
                    damage_window: world.enemy_damage_window_active,
                    damage_applied: session
                        .runtime()
                        .game_state
                        .fields
                        .damage_applied_for_current_enemy_action,
                    hostile_target: session
                        .runtime()
                        .game_state
                        .fields
                        .hostile_target_in_crosshair,
                    enemy_runtime,
                    random_state: session.game_random_state(),
                });
            }
        }
    }
    Ok(records)
}

/// The per-shot evidence table, in the same shape the emulator driver writes.
pub fn write_shot_log(records: &[ShotRecord], path: &Path) -> Result<(), String> {
    let mut text = String::from(
        "label\tframes\tsimulation_ms\tscreen\thud_branch\ttriangles\tsprites\tdigest\tcamera\tlocation\tsection\tmode\tmap\thealth\tmoney\tinventory\tdefeated\tactive\taimed\tdamage_window\tdamage_applied\thostile\tenemy_runtime\trandom_state\n",
    );
    for record in records {
        text.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:016x}\t{}\t{}\t{}\t{:?}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            record.label,
            record.frames,
            record.simulation_millis,
            record.screen,
            record.hud_branch,
            record.triangles,
            record.sprites,
            record.digest,
            record.camera,
            record.location,
            record.section,
            record.mode,
            record.map_available,
            record.health,
            record.money,
            record.inventory_count,
            record.defeated,
            record.active_enemy,
            record.aimed_enemy,
            record.damage_window,
            record.damage_applied,
            record.hostile_target,
            record.enemy_runtime,
            record.random_state,
        ));
    }
    std::fs::write(path, text).map_err(|error| format!("{}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The route vocabulary parses, and the `k=v` tokens the *other* consumers
    /// read are ignored rather than rejected.
    #[test]
    fn the_shared_route_format_parses() {
        let steps = parse(
            "# a comment\n\
             wait 6000 frames=4\n\
             tap SOFT1 60 1500 frames=1 settle_frames=8\n\
             hold LEFT ms=1500 frames=150\n\
             release LEFT ms=800 frames=8\n\
             shot world-start layer=3d port=absent reason=whatever\n",
        )
        .expect("the route parses");
        assert_eq!(
            steps,
            vec![
                Step::Wait {
                    frames: 4,
                    millis: 6000
                },
                Step::Tap {
                    key: HostKey::Backspace,
                    frames: 1,
                    millis: 60,
                    settle: 8,
                    settle_millis: 1500
                },
                Step::Hold {
                    key: HostKey::Left,
                    frames: 150,
                    millis: 1500
                },
                Step::Release {
                    key: HostKey::Left,
                    frames: 8,
                    millis: 800
                },
                Step::Shot {
                    label: "world-start".to_string()
                },
            ]
        );
    }

    /// The emulator's millisecond positionals must not be read as frames. A
    /// route says `tap SOFT1 60 1500`, and taking `60` as a frame count would
    /// run sixty frames of held input on this side -- but they *are* read as
    /// the simulation clock's budget, through the same
    /// named-then-positional-then-default order `HeadlessCapture` uses.
    #[test]
    fn millisecond_positionals_are_not_frame_counts() {
        let steps = parse("tap FIRE 60 2000\n").expect("parses");
        assert_eq!(
            steps,
            vec![Step::Tap {
                key: HostKey::Enter,
                frames: 1,
                millis: 60,
                settle: 1,
                settle_millis: 2000
            }]
        );
    }

    /// RNG control and reference pacing are part of the shared route language,
    /// even though only the seed changes Rust state and only the FPS directive
    /// changes FreeJ2ME pacing. Keeping both parseable on this side prevents a
    /// reference-only directive from silently splitting one route into two.
    #[test]
    fn deterministic_reference_directives_parse() {
        assert_eq!(
            parse(
                "seed -42\n\
                 fps 20\n\
                 expect location=1 section=0 mode=dialogue map=true health=67 money=50 inventory=2 quest=127 defeated=2 random=1234\n"
            )
            .unwrap(),
            vec![
                Step::SeedRandom { seed: -42 },
                Step::ReferenceFps {
                    frames_per_second: 20
                },
                Step::ExpectState {
                    location: Some(1),
                    section: Some(0),
                    mode: Some(WorldMode::Dialogue),
                    map: Some(true),
                    health: Some(67),
                    money: Some(50),
                    inventory_count: Some(2),
                    quest_item: Some(127),
                    defeated: Some(2),
                    random_state: Some(1234),
                },
            ]
        );
        assert!(parse("seed eventually\n").is_err());
        assert!(parse("fps fast\n").is_err());
        assert!(parse("expect map=perhaps\n").is_err());
    }

    /// The defaults are the emulator driver's, not zero: an omitted `tap`
    /// duration is 60 ms held and 200 ms settled, and an omitted `hold` or
    /// `wait` duration is nothing at all.
    #[test]
    fn the_duration_defaults_match_the_emulator_driver() {
        assert_eq!(
            parse("tap FIRE\n").unwrap(),
            vec![Step::Tap {
                key: HostKey::Enter,
                frames: 1,
                millis: 60,
                settle: 1,
                settle_millis: 200
            }]
        );
        assert_eq!(
            parse("hold UP frames=3\n").unwrap(),
            vec![Step::Hold {
                key: HostKey::Up,
                frames: 3,
                millis: 0
            }]
        );
        assert_eq!(
            parse("wait frames=2\n").unwrap(),
            vec![Step::Wait {
                frames: 2,
                millis: 0
            }]
        );
    }

    /// The gameplay directive drops the emulator's route into the world, so the
    /// preamble is not replayed into a live gameplay screen -- but it keeps the
    /// last step's settle, which is the part of the preamble the device spends
    /// with the world live.
    #[test]
    fn the_gameplay_directive_discards_the_preamble() {
        let steps = parse(
            "wait 6000 frames=1\n\
             tap SOFT1 60 1500\n\
             tap SOFT2 60 6000 frames=1 settle_frames=60\n\
             #! port-skip-to-gameplay\n\
             shot world-start layer=3d\n",
        )
        .expect("parses");
        assert_eq!(
            steps,
            vec![
                Step::EnterGameplay,
                Step::Wait {
                    frames: 60,
                    millis: 6000
                },
                Step::Shot {
                    label: "world-start".to_string()
                }
            ],
            "SOFT1 would open the in-game menu and FIRE would shoot"
        );
    }

    /// An ordinary comment stays a comment; only `#!` is a directive, and an
    /// unrecognised directive is ignored rather than treated as a command.
    #[test]
    fn comments_are_not_directives() {
        assert_eq!(
            parse("# port-skip-to-gameplay\nwait 1 frames=2\n")
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            parse("#! something-else\nwait 1 frames=2\n").unwrap().len(),
            1
        );
    }

    /// An unknown verb or key is an error, never a silently dropped keystroke.
    #[test]
    fn an_unknown_command_is_rejected() {
        assert!(parse("jump UP\n").is_err());
        assert!(parse("tap MIDDLE\n").is_err());
        assert!(parse("wait frames=soon\n").is_err());
    }

    /// The soft keys keep the device's sides: SOFT1 is the left key.
    #[test]
    fn the_soft_keys_keep_their_sides() {
        use stalker_game_xlat::screen_state::key_code;
        assert_eq!(
            crate::input::device_key_code(key_of("SOFT1").unwrap()),
            Some(key_code::SOFT_LEFT)
        );
        assert_eq!(
            crate::input::device_key_code(key_of("SOFT2").unwrap()),
            Some(key_code::SOFT_RIGHT)
        );
        assert_eq!(key_of("NUM0"), Some(HostKey::Digit(0)));
        assert_eq!(key_of("NUM9"), Some(HostKey::Digit(9)));
        assert_eq!(key_of("NUMx"), None);
    }
}
