//! CLI over [`stalker_play_export::build_bundle`].

use std::path::PathBuf;

use stalker_play_export::{build_bundle, digest, Result, BUNDLE_FILE};

fn usage() -> String {
    "usage: stalker-play-export --originals <directory> --output <directory>".to_owned()
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let mut originals: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = None;
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--originals" => originals = Some(arguments.next().ok_or_else(usage)?.into()),
            "--output" => output = Some(arguments.next().ok_or_else(usage)?.into()),
            _ => return Err(usage().into()),
        }
    }
    let originals = originals.ok_or_else(usage)?;
    let output = output.ok_or_else(usage)?;

    let mut built = build_bundle(&originals)?;
    built.manifest.bundle_bytes = built.bytes.len() as u64;
    built.manifest.bundle_sha256 = digest(&built.bytes);

    std::fs::create_dir_all(&output)?;
    std::fs::write(output.join(BUNDLE_FILE), &built.bytes)?;
    let mut json = serde_json::to_string_pretty(&built.manifest)?;
    json.push('\n');
    std::fs::write(output.join("manifest.json"), json)?;
    println!(
        "play bundle: {} members, {} bytes ({} archive members left behind)",
        built.manifest.members,
        built.bytes.len(),
        built.dropped.len()
    );
    Ok(())
}
