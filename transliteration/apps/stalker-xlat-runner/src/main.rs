//! `stalker-linux` entry point.
//!
//! Usage: `stalker-linux --jar <archive.jar> [--renderer=gpu|cpu]`
//!
//! Bevy owns the window, event loop and input; the host owns the
//! `wgpu::Surface`, framebuffer and MMAPI-to-desktop audio adapter. See the
//! crate docs for why.

use stalker_linux::app::{self, HostConfig, N70_CANVAS};
use stalker_linux::{archive_path, renderer_choice, RendererChoice, REQUIRED_PLUGINS};

/// Parses `--location=<n>`: start gameplay there rather than at the menu.
///
/// Reaching any level but the first needs map travel, which needs the unlock
/// item, so without this reproducing anything on a later level means replaying
/// the campaign to get to it.
fn start_location(arguments: &[String]) -> Option<i32> {
    arguments
        .iter()
        .find_map(|argument| argument.strip_prefix("--location="))
        .and_then(|value| value.parse().ok())
}

/// Parses `--sublevel=<n>` for a direct-level diagnostic.
///
/// This is meaningful only together with `--location`: the location is loaded
/// normally first, then the session executes the recovered section-swap
/// transaction to reach this destination.
fn start_sublevel(arguments: &[String]) -> Option<i8> {
    arguments
        .iter()
        .find_map(|argument| argument.strip_prefix("--sublevel="))
        .and_then(|value| value.parse().ok())
}

/// Parses `--viewpoint=<n>`, the source arrival pose for a connection sweep.
fn start_viewpoint(arguments: &[String]) -> Option<i8> {
    arguments
        .iter()
        .find_map(|argument| argument.strip_prefix("--viewpoint="))
        .and_then(|value| value.parse().ok())
}

/// Parses `--connection=<n>`, the authored viewpoint to traverse toward.
fn start_connection(arguments: &[String]) -> Option<i8> {
    arguments
        .iter()
        .find_map(|argument| argument.strip_prefix("--connection="))
        .and_then(|value| value.parse().ok())
}

/// Parses `--dump-frame=<path>`.
///
/// Writes the finished device framebuffer as a PNG at its true 176x208 size.
/// A window that opens without an error proves nothing about what is in it;
/// this is how a frame gets looked at.
fn dump_frame_path(arguments: &[String]) -> Option<String> {
    arguments
        .iter()
        .find_map(|argument| argument.strip_prefix("--dump-frame=").map(str::to_string))
}

/// Parses `--<name>=<value>`.
fn option(arguments: &[String], name: &str) -> Option<String> {
    let prefix = format!("--{name}=");
    arguments
        .iter()
        .find_map(|argument| argument.strip_prefix(&prefix).map(str::to_string))
}

/// Prints the exact interaction records parsed from the selected `/lN`.
///
/// This is deliberately a view of `World.interactiveRecords`, not a second
/// level parser.  Campaign diagnostics use it to connect authored entities to
/// the speaker/item codes that `dispatchWorldEntityInteraction` will consume.
fn dump_interactions(session: &stalker_linux::session::Session) {
    use stalker_game_xlat::level_limits::level_record;

    println!("location\tsection\tentity\ttrigger\tobject\tx\ty\tz\tyaw\tmin_pitch\tmax_pitch");
    for section in 0..session.world().sublevel_count.max(0) as usize {
        let count = session.world().interactive_count_by_sublevel[section].max(0) as usize;
        for entity in 0..count {
            let record = &session.world().interactive_records[section][entity];
            println!(
                "{}\t{section}\t{entity}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                session.world().current_location_id,
                record[level_record::INTERACTIVE_TRIGGER_CODE] as i32 as i16,
                record[level_record::INTERACTIVE_OBJECT_ID] as i32 as i8,
                record[level_record::INTERACTIVE_X],
                record[level_record::INTERACTIVE_Y],
                record[level_record::INTERACTIVE_Z],
                session.world().interactive_yaw_degrees[entity],
                session.world().interactive_min_pitch_degrees[entity],
                session.world().interactive_max_pitch_degrees[entity],
            );
        }
    }
    println!("location\tsection\treward_index\treward_item");
    for section in 0..session.world().sublevel_count.max(0) as usize {
        let count = session.world().clear_reward_count_by_sublevel[section].max(0) as usize;
        for reward_index in 0..count {
            println!(
                "{}\t{section}\t{reward_index}\t{}",
                session.world().current_location_id,
                session.world().sublevel_clear_reward_item_ids[section][reward_index],
            );
        }
    }
    println!(
        "location\tsection\tenemy\tviewpoint\tobject\tx\tground_y\tz\tyaw\tmin_pitch\tmax_pitch"
    );
    for section in 0..session.world().sublevel_count.max(0) as usize {
        let count = session.world().enemy_count_by_sublevel[section].max(0) as usize;
        for enemy in 0..count {
            let record = &session.world().enemy_spawn_records[section][enemy];
            println!(
                "{}\t{section}\t{enemy}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                session.world().current_location_id,
                record[level_record::ENEMY_CONNECTION_INDEX] as i32 - 1,
                record[level_record::ENEMY_OBJECT_ID] as i32 as i8,
                record[level_record::ENEMY_X],
                record[level_record::ENEMY_GROUND_Y],
                record[level_record::ENEMY_Z],
                session.world().enemy_yaw_degrees[enemy],
                session.world().enemy_min_pitch_degrees[enemy],
                session.world().enemy_max_pitch_degrees[enemy],
            );
        }
    }
}

/// Runs one shared route script and writes a frame per `shot`.
///
/// The scripts in `tools/transliteration/java-me/routes` are the *same files* that drive
/// FreeJ2ME-Plus through `tools/transliteration/java-me/HeadlessCapture.java`, so the two
/// runtimes receive the same keystrokes in the same order and
/// `tools/transliteration/compare_java_me_frames.py` can pair the frames by label.
///
/// The record store is a **fresh scratch directory**, never the player's: every
/// route on the emulator side starts from a fresh install with no RMS, and a
/// capture run must not be able to overwrite a save.
fn run_script(archive: &std::path::Path, script: &str, capture: &str) -> i32 {
    let text = match std::fs::read_to_string(script) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("stalker-linux: {script}: {error}");
            return 1;
        }
    };
    let steps = match stalker_linux::script::parse(&text) {
        Ok(steps) => steps,
        Err(error) => {
            eprintln!("stalker-linux: {script}: {error}");
            return 1;
        }
    };

    let storage = std::env::temp_dir().join(format!("stalker-script-rms-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&storage);
    let mut session =
        match stalker_linux::session::Session::open_with_storage(archive, N70_CANVAS, &storage) {
            Ok(session) => session,
            Err(error) => {
                eprintln!("stalker-linux: {error}");
                return 1;
            }
        };

    // A capture runs on the route's own timeline, not the machine's: the
    // simulation clock is advanced by exactly the milliseconds the route
    // declares. Without that, the 200 ms input acceleration, the 1000 ms weapon
    // switch and the 300 ms aim snap all depend on how fast this host
    // rasterised the previous frame, and two runs of the same route disagree.
    session.use_virtual_clock(0);

    let out = std::path::PathBuf::from(capture);
    if let Err(error) = std::fs::create_dir_all(&out) {
        eprintln!("stalker-linux: {capture}: {error}");
        return 1;
    }
    let records = match stalker_linux::script::run(&mut session, &steps, &out) {
        Ok(records) => records,
        Err(error) => {
            eprintln!("stalker-linux: {error}");
            return 1;
        }
    };
    if let Err(error) = stalker_linux::script::write_shot_log(&records, &out.join("shots.tsv")) {
        eprintln!("stalker-linux: {error}");
        return 1;
    }
    let _ = std::fs::remove_dir_all(&storage);
    for record in &records {
        println!(
            "shot {} screen={} hud={} triangles={} sprites={} digest={:016x} location={} section={} mode={:?} map={} health={} money={} inventory={} defeated={} active={} aimed={} damage_window={} damage_applied={} hostile={} time={} runtime=[{}] random={}",
            record.label,
            record.screen,
            record.hud_branch,
            record.triangles,
            record.sprites,
            record.digest,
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
            record.simulation_millis,
            record.enemy_runtime,
            record.random_state,
        );
    }
    let section = session.world().current_sublevel_id.max(0) as usize;
    let enemy_count = session
        .world()
        .enemy_count_by_sublevel
        .get(section)
        .copied()
        .unwrap_or(0)
        .max(0) as usize;
    let defeated = session
        .world()
        .enemy_defeated_by_sublevel
        .get(section)
        .map(|entries| {
            entries
                .iter()
                .take(enemy_count)
                .copied()
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let active = session.world().active_enemy_index;
    let active_state = usize::try_from(active).ok().map(|index| {
        (
            session.world().enemy_inside_aim_bounds[index],
            session.world().enemy_visible_at_current_viewpoint[index],
            session.world().enemy_movement_direction[index],
            session.world().enemy_yaw_degrees[index],
            session.world().enemy_min_pitch_degrees[index],
            session.world().enemy_max_pitch_degrees[index],
        )
    });
    println!(
        "final location={} section={} mode={:?} map={} paused={} ending={} health={} enemies={:?} active={} active_state={:?} aimed={} hostile={} aim={:+.1}/{:+.1}",
        session.world().current_location_id,
        session.world().current_sublevel_id,
        session.world().world_mode,
        session.runtime().game_state.fields.map_available,
        session.world().simulation_paused,
        session.runtime().game_state.fields.ending_cutscene_active,
        session.runtime().game_state.current_health,
        defeated,
        active,
        active_state,
        session.world().aimed_enemy_index,
        session.runtime().game_state.fields.hostile_target_in_crosshair,
        session.world().aim_yaw_degrees,
        session.world().aim_pitch_degrees,
    );
    println!("{} frames captured into {capture}", records.len());
    0
}

/// Runs the composed fresh-game campaign diagnostic in an isolated RMS store.
fn run_campaign(archive: &std::path::Path) -> i32 {
    let storage = std::env::temp_dir().join(format!("stalker-campaign-rms-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&storage);
    let mut session =
        match stalker_linux::session::Session::open_with_storage(archive, N70_CANVAS, &storage) {
            Ok(session) => session,
            Err(error) => {
                eprintln!("stalker-linux: {error}");
                return 1;
            }
        };
    session.use_virtual_clock(0);
    let result = stalker_linux::campaign::run(&mut session);
    let _ = std::fs::remove_dir_all(&storage);
    match result {
        Ok(report) => {
            for (index, checkpoint) in report.checkpoints.iter().enumerate() {
                println!("campaign\t{}\t{checkpoint}", index + 1);
            }
            println!(
                "campaign complete: {} checkpoints",
                report.checkpoints.len()
            );
            0
        }
        Err(error) => {
            eprintln!("campaign stopped: {error}");
            eprintln!(
                "state: location {} section {} mode {:?} screen {:?}",
                session.world().current_location_id,
                session.world().current_sublevel_id,
                session.world().world_mode,
                session.active_screen(),
            );
            1
        }
    }
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();

    let renderer = match renderer_choice(&arguments) {
        Ok(renderer) => renderer,
        Err(error) => {
            eprintln!("stalker-linux: {error}");
            eprintln!("  --renderer=gpu   share the museum's wgpu path (default)");
            eprintln!("  --renderer=cpu   deterministic software rasteriser");
            std::process::exit(2);
        }
    };

    let Some(archive) = archive_path(&arguments) else {
        eprintln!("stalker-linux: no archive given");
        eprintln!("usage: stalker-linux --jar <archive.jar> [--renderer=gpu|cpu]");
        eprintln!("       [--dump-frame=<path>.png] [--world-only] [--gameplay]");
        eprintln!("       [--location=<n> [--sublevel=<n>]]  direct diagnostic");
        eprintln!("       [--viewpoint=<n> --connection=<n>]  live section walk");
        eprintln!("       [--location=<n> --dump-interactions] authored triggers");
        eprintln!("       [--renderer=cpu --campaign-audit] composed fresh journey");
        eprintln!("       [--script=<route>.txt --capture-dir=<dir>]");
        eprintln!();
        eprintln!("keys: WASD or arrows aim, Space/Enter fire, Q menu, E map or");
        eprintln!("      weapon, R reload, F walk through, H first aid, Z scope.");
        eprintln!("      The device keypad is on the number row.");
        eprintln!();
        eprintln!("The game reads your own JAR directly -- there is no conversion");
        eprintln!("step and nothing is redistributed.");
        std::process::exit(2);
    };

    let archive = std::path::PathBuf::from(archive);
    if !archive.exists() {
        eprintln!("stalker-linux: {}: no such file", archive.display());
        std::process::exit(1);
    }
    let direct_location = start_location(&arguments);
    let direct_sublevel = start_sublevel(&arguments);
    let direct_viewpoint = start_viewpoint(&arguments);
    let direct_connection = start_connection(&arguments);
    if direct_sublevel.is_some() && direct_location.is_none() {
        eprintln!("stalker-linux: --sublevel needs --location=<n>");
        std::process::exit(2);
    }
    if direct_viewpoint.is_some() && direct_sublevel.is_none() {
        eprintln!("stalker-linux: --viewpoint needs --location and --sublevel");
        std::process::exit(2);
    }
    if direct_connection.is_some()
        && (direct_location.is_none() || direct_sublevel.is_none() || direct_viewpoint.is_none())
    {
        eprintln!("stalker-linux: --connection needs --location, --sublevel and --viewpoint");
        std::process::exit(2);
    }
    if direct_connection.is_some() && renderer != RendererChoice::Cpu {
        eprintln!("stalker-linux: --connection is a deterministic --renderer=cpu diagnostic");
        std::process::exit(2);
    }
    if arguments
        .iter()
        .any(|argument| argument == "--dump-interactions")
        && (direct_location.is_none() || renderer != RendererChoice::Cpu)
    {
        eprintln!("stalker-linux: --dump-interactions needs --renderer=cpu and --location=<n>");
        std::process::exit(2);
    }
    if arguments
        .iter()
        .any(|argument| argument == "--campaign-audit")
        && renderer != RendererChoice::Cpu
    {
        eprintln!("stalker-linux: --campaign-audit requires --renderer=cpu");
        std::process::exit(2);
    }

    eprintln!("stalker-linux");
    eprintln!("  archive : {}", archive.display());
    eprintln!(
        "  renderer: {}",
        match renderer {
            RendererChoice::Gpu => "gpu (wgpu 27, shared shader)",
            RendererChoice::Cpu => "cpu (deterministic)",
        }
    );
    eprintln!("  plugins : {}", REQUIRED_PLUGINS.join(", "));

    // `--script` drives a shared route file and captures one frame per `shot`.
    // It always uses the deterministic CPU path: the comparison suite needs the
    // same pixels on every run, and a windowed presentation adds nothing to a
    // capture.
    if let Some(script) = option(&arguments, "script") {
        let Some(capture) = option(&arguments, "capture-dir") else {
            eprintln!("stalker-linux: --script needs --capture-dir=<dir>");
            std::process::exit(2);
        };
        std::process::exit(run_script(&archive, &script, &capture));
    }
    if arguments
        .iter()
        .any(|argument| argument == "--campaign-audit")
    {
        std::process::exit(run_campaign(&archive));
    }

    // The CPU rasteriser composites the frame either way -- the GPU's job here
    // is presentation. `--renderer=cpu` therefore means "render one frame
    // headlessly and report it", which is what the deterministic tests do; it
    // is not a second window path pretending to be one.
    if renderer == RendererChoice::Cpu {
        match stalker_linux::session::Session::open(&archive, N70_CANVAS) {
            Ok(mut session) => {
                let mut diagnostic_outcome = None;
                // A one-frame CPU diagnostic must be reproducible across
                // processes. Set the clock before any optional direct-level
                // bootstrap so enemy initialization, animation poses and the
                // geometry report cannot depend on how long this process took
                // to start. Windowed gameplay keeps the real wall clock; route
                // capture establishes its own declared virtual timeline.
                session.use_virtual_clock(0);
                // `--world-only` suppresses the 2D overlay. Every screen is
                // fullscreen, so without it a captured frame can only show the
                // screen -- which is why a level full of empty meshes went
                // unnoticed for as long as it did.
                if arguments.iter().any(|argument| argument == "--world-only") {
                    session.set_draw_screens(false);
                }
                // `--gameplay`/`--location` are explicit diagnostics. They
                // bootstrap and load a valid fresh-game world before invoking
                // `Application.resumeGameplay`; ordinary windowed play takes
                // the menu's recovered NEW GAME route instead.
                match direct_location {
                    Some(location) => {
                        session.enter_gameplay_at(location);
                        if let Some(sublevel) = direct_sublevel {
                            let result = match direct_viewpoint {
                                Some(viewpoint) => session
                                    .enter_sublevel_viewpoint_for_diagnostic(sublevel, viewpoint),
                                None => session.enter_sublevel_for_diagnostic(sublevel),
                            };
                            if let Err(error) = result {
                                eprintln!(
                                    "stalker-linux: location {location} sublevel {sublevel}: {error}"
                                );
                                std::process::exit(1);
                            }
                            if let Some(connection) = direct_connection {
                                // Let FINALIZE load the source at its requested
                                // viewpoint before beginning the real walk.
                                session.frame();
                                match session.traverse_connection_for_diagnostic(connection) {
                                    Ok(outcome) => diagnostic_outcome = Some(outcome),
                                    Err(error) => {
                                        eprintln!(
                                            "stalker-linux: location {location} sublevel {sublevel} connection {connection}: {error}"
                                        );
                                        std::process::exit(1);
                                    }
                                }
                            }
                        }
                    }
                    None => {
                        if arguments.iter().any(|argument| argument == "--gameplay") {
                            session.enter_gameplay_at(0);
                        }
                    }
                }
                if arguments
                    .iter()
                    .any(|argument| argument == "--dump-interactions")
                {
                    dump_interactions(&session);
                }
                let outcome = diagnostic_outcome.unwrap_or_else(|| session.frame().clone());
                eprintln!("  showing : {}", session.showing);
                println!(
                    "frame: {} triangles drawn, {} pixels written, digest {:016x}",
                    outcome.triangles_drawn, outcome.pixels_written, outcome.digest
                );
                println!(
                    "hud: {} calls replayed, {} unrecognised, {} unresolved images",
                    session.last_replay.executed,
                    session.last_replay.unrecognised.len(),
                    session.last_replay.unresolved_images.len(),
                );
                // Which branch of `Hud.render()` the frame took. Every branch
                // draws now; the report stays because an empty overlay and a
                // refused branch look identical on screen, so any future hole
                // is named rather than silent.
                if let Some(branch) = session.runtime().hud.last_render_branch {
                    println!(
                        "hud branch: {branch:?}{}",
                        if branch.is_driven() {
                            ""
                        } else {
                            " (not driven; it draws nothing)"
                        }
                    );
                }
                let geometry = session.geometry_report();
                println!(
                    "world: {} batches, {} triangles, {} sprites, {} hidden, \
                     {} without geometry, {} clipped, {} unresolved",
                    geometry.batches.len(),
                    geometry.triangles(),
                    geometry.sprites,
                    geometry.hidden_meshes,
                    geometry.meshes_without_geometry,
                    geometry.fully_clipped_meshes,
                    geometry.unresolved_meshes,
                );
                println!("camera: {}", session.camera_report());
                let (resolved, unresolved) = session.texture_report();
                println!(
                    "textures: {resolved} resolved, {} unresolved {unresolved:?}",
                    unresolved.len()
                );
                if let Some(path) = dump_frame_path(&arguments) {
                    let mut rgba = Vec::with_capacity(session.pixels().len() * 4);
                    for pixel in session.pixels() {
                        rgba.push(((pixel >> 16) & 0xFF) as u8);
                        rgba.push(((pixel >> 8) & 0xFF) as u8);
                        rgba.push((pixel & 0xFF) as u8);
                        rgba.push(((pixel >> 24) & 0xFF) as u8);
                    }
                    match image::RgbaImage::from_raw(N70_CANVAS.width, N70_CANVAS.height, rgba) {
                        Some(buffer) => match buffer.save(&path) {
                            Ok(()) => println!("wrote {path}"),
                            Err(error) => eprintln!("stalker-linux: {path}: {error}"),
                        },
                        None => eprintln!("stalker-linux: the frame is not the canvas size"),
                    }
                }
            }
            Err(error) => {
                eprintln!("stalker-linux: {error}");
                std::process::exit(1);
            }
        }
        return;
    }

    app::run(HostConfig {
        archive,
        canvas: N70_CANVAS,
        start_location: start_location(&arguments),
    });
}
