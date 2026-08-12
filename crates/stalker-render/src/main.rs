use stalker_render::{load_catalog_scene, render, SnapshotOptions};
use std::env;
use std::error::Error;
use std::path::PathBuf;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

struct Arguments {
    database: PathBuf,
    model_sha256: String,
    archive: String,
    output: PathBuf,
    width: u32,
    height: u32,
    animation_time_ms: f32,
    show_back_faces: bool,
}

fn usage() -> &'static str {
    "usage: stalker-snapshot --database <resources.sqlite3> --model-sha256 <hash> --archive <name> --output <image.png> [--width <pixels> --height <pixels> --animation-time-ms <time> --show-back-faces]"
}

fn arguments() -> Result<Arguments> {
    let mut database = None;
    let mut model_sha256 = None;
    let mut archive = None;
    let mut output = None;
    let mut width = 320;
    let mut height = 240;
    let mut animation_time_ms = 0.0;
    let mut show_back_faces = false;
    let mut values = env::args().skip(1);
    while let Some(argument) = values.next() {
        match argument.as_str() {
            "--database" => database = values.next().map(PathBuf::from),
            "--model-sha256" => model_sha256 = values.next(),
            "--archive" => archive = values.next(),
            "--output" => output = values.next().map(PathBuf::from),
            "--width" => width = values.next().ok_or(usage())?.parse()?,
            "--height" => height = values.next().ok_or(usage())?.parse()?,
            "--animation-time-ms" => {
                animation_time_ms = values.next().ok_or(usage())?.parse()?;
            }
            "--show-back-faces" => show_back_faces = true,
            "-h" | "--help" => {
                println!("{}", usage());
                std::process::exit(0);
            }
            _ => return Err(format!("unknown argument {argument:?}\n{}", usage()).into()),
        }
    }
    Ok(Arguments {
        database: database.ok_or(usage())?,
        model_sha256: model_sha256.ok_or(usage())?,
        archive: archive.ok_or(usage())?,
        output: output.ok_or(usage())?,
        width,
        height,
        animation_time_ms,
        show_back_faces,
    })
}

fn run(arguments: Arguments) -> Result<()> {
    let loaded = load_catalog_scene(
        &arguments.database,
        &arguments.model_sha256,
        &arguments.archive,
    )?;
    let snapshot = render(
        &loaded.scene,
        &loaded.textures,
        SnapshotOptions {
            width: arguments.width,
            height: arguments.height,
            animation_time_ms: arguments.animation_time_ms,
            show_back_faces: arguments.show_back_faces,
            ..SnapshotOptions::default()
        },
    )?;
    if let Some(parent) = arguments.output.parent() {
        std::fs::create_dir_all(parent)?;
    }
    snapshot.save_png(&arguments.output)?;
    let textures = loaded
        .texture_sha256
        .iter()
        .flatten()
        .cloned()
        .collect::<Vec<_>>()
        .join(",");
    println!(
        "{}\t{}\t{}\t{:016x}\t{}\t{}",
        arguments.model_sha256,
        arguments.archive,
        textures,
        snapshot.fnv1a64(),
        snapshot.foreground_pixels(),
        arguments.output.display()
    );
    Ok(())
}

fn main() {
    if let Err(error) = arguments().and_then(run) {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}
