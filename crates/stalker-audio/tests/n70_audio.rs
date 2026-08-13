//! Corpus evidence for the audio parsers.
//!
//! The N70 baseline blobs are pinned exactly (frame modes, counts,
//! durations, and the menu track's structure), and every `.amr`/`.mid`
//! entry of every surviving top-level JAR must parse — the repository rule
//! that parsers face every applicable unique corpus blob. Skipped silently
//! when `_originals/` is absent, like every other corpus-gated test.

use std::io::Read;
use std::path::PathBuf;

fn originals_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_originals")
}

fn jar_entries(path: &PathBuf, suffixes: &[&str]) -> Vec<(String, Vec<u8>)> {
    let file = std::fs::File::open(path).expect("corpus jar opens");
    let mut archive = zip::ZipArchive::new(file).expect("corpus jar is a zip");
    let mut entries = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).expect("corpus entry reads");
        let name = entry.name().to_owned();
        if suffixes.iter().any(|suffix| name.ends_with(suffix)) {
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).expect("corpus entry bytes");
            entries.push((name, bytes));
        }
    }
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    entries
}

#[test]
fn the_n70_baseline_blobs_parse_with_the_recovered_shape() {
    let jar = originals_dir().join("Stalker_ru_nokn70.jar");
    if !jar.exists() {
        return; // original archives are intentionally not distributed
    }
    let entries = jar_entries(&jar, &[".amr", ".mid"]);
    let names: Vec<&str> = entries.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        names,
        ["0.mid", "1.amr", "2.amr", "3.amr", "4.amr", "5.amr"],
        "the six-track N70 set is exactly the recovered table"
    );

    // The five effects: single-mode MR122 streams with exact frame counts.
    let expected_frames = [(1usize, 27usize), (2, 16), (3, 5), (4, 19), (5, 54)];
    for (index, frames) in expected_frames {
        let (_, bytes) = &entries[index];
        let track = stalker_audio::amr::parse(bytes).expect("baseline AMR parses");
        assert_eq!(track.frames.len(), frames, "{index}.amr frame count");
        assert_eq!(track.uniform_mode(), Some(7), "{index}.amr is all-MR122");
        assert_eq!(track.duration_millis(), frames as u32 * 20);
        assert!(track.frames.iter().all(|frame| frame.quality_ok));
    }

    // The menu track: format 1, 11 tracks, 960 PPQN, one 70 BPM tempo,
    // 696 sounding notes across ten channels, ~29.1 s.
    let (_, midi_bytes) = &entries[0];
    let song = stalker_audio::midi::parse(midi_bytes).expect("baseline SMF parses");
    assert_eq!(song.format, 1);
    assert_eq!(song.track_count, 11);
    assert_eq!(song.ticks_per_quarter, 960);
    assert_eq!(song.notes.len(), 696);
    let channels: std::collections::BTreeSet<u8> =
        song.notes.iter().map(|note| note.channel).collect();
    assert_eq!(channels.len(), 10);
    assert!(channels.contains(&9), "the percussion channel is used");
    // 32640 ticks at 857143 us per 960-tick quarter.
    assert_eq!(song.duration_us, 29_142_862);

    // The placeholder synth renders the full song deterministically.
    let rendered = stalker_audio::synth::render(&song);
    let seconds = rendered.len() as f64 / f64::from(stalker_audio::synth::SAMPLE_RATE);
    assert!((29.0..30.0).contains(&seconds), "rendered {seconds} s");
    assert!(rendered.iter().any(|&sample| sample.abs() > 0.05));
    assert!(rendered.iter().all(|&sample| sample.abs() <= 0.9));
    assert_eq!(rendered, stalker_audio::synth::render(&song));
}

#[test]
fn every_surviving_builds_audio_blobs_parse() {
    let originals = originals_dir();
    if !originals.exists() {
        return; // original archives are intentionally not distributed
    }
    let mut jars: Vec<PathBuf> = std::fs::read_dir(&originals)
        .expect("originals directory lists")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("jar"))
        })
        .collect();
    jars.sort();
    assert!(!jars.is_empty(), "the corpus holds top-level jars");
    let mut amr_blobs = 0usize;
    let mut midi_blobs = 0usize;
    for jar in &jars {
        for (name, bytes) in jar_entries(&jar.clone(), &[".amr", ".mid"]) {
            let label = format!("{}!{name}", jar.file_name().unwrap().to_string_lossy());
            if name.ends_with(".amr") {
                let track = stalker_audio::amr::parse(&bytes)
                    .unwrap_or_else(|error| panic!("{label}: {error}"));
                assert!(track.duration_millis() > 0, "{label} has frames");
                amr_blobs += 1;
            } else {
                let song = stalker_audio::midi::parse(&bytes)
                    .unwrap_or_else(|error| panic!("{label}: {error}"));
                assert!(!song.notes.is_empty(), "{label} has notes");
                midi_blobs += 1;
            }
        }
    }
    // The recovered cross-build inventory: 22 AMR blobs and 140 MIDI blobs
    // across the surviving top-level distributions.
    assert!(amr_blobs >= 20, "swept {amr_blobs} AMR blobs");
    assert!(midi_blobs >= 100, "swept {midi_blobs} MIDI blobs");
}
