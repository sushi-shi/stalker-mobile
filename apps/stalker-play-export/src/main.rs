//! CLI over [`stalker_play_export::build_tree`].

use std::path::PathBuf;

use stalker_play_export::{build_tree, write_tree, Result};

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

    let tree = build_tree(&originals)?;
    write_tree(&tree, &output)?;
    println!(
        "play tree: {} members, {} bytes, {} languages ({}) ({} archive members left behind)",
        tree.manifest.members.len(),
        tree.manifest.content_bytes,
        tree.manifest.languages.len(),
        tree.manifest
            .languages
            .iter()
            .map(|language| language.tag.as_str())
            .collect::<Vec<_>>()
            .join(" "),
        tree.dropped.len()
    );
    Ok(())
}
