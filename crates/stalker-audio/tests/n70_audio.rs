//! Corpus evidence for the audio parsers.
//!
//! The N70 baseline blobs are pinned exactly (frame modes, counts,
//! durations, and the menu track's structure), and every `.amr`/`.mid`
//! entry of every surviving top-level JAR must parse — the repository rule
//! that parsers face every applicable unique corpus blob. Skipped silently
//! when `_originals/` is absent, like every other corpus-gated test.

use std::collections::BTreeSet;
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
    let jar = originals_dir().join("nokia-n70_ru.jar");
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

/// The menu track does not clip at the shipped playback level.
///
/// A playtest reported the menu music as too loud and "corrupted". Neither
/// complaint was about the recovered data. Clipping was never the cause --
/// the renderer bounds its output below full scale and the menu balance scales
/// it further down -- and this pins that, so a later change to the gain mapping
/// cannot introduce clipping unnoticed.
///
/// The "corrupted" half was the timbre, and it was real: the voices were
/// naive square/sawtooth/triangle oscillators with no band limiting, rendered
/// at 22.05 kHz. The track's top note is 1397 Hz against an 11025 Hz Nyquist,
/// so only seven harmonics fit below it and a square's remaining harmonics
/// folded back into the audible range as inharmonic aliasing. The oscillators
/// are PolyBLEP-corrected now and the render rate is 44.1 kHz;
/// `the_oscillators_are_band_limited` holds that. The timbre remains an
/// approximation of a device synthesizer no build carries.
#[test]
fn the_menu_track_does_not_clip_at_the_shipped_level() {
    let jar = originals_dir().join("nokia-n70_ru.jar");
    if !jar.exists() {
        return;
    }
    let entries = jar_entries(&jar, &["0.mid"]);
    let (_, bytes) = entries
        .iter()
        .find(|(name, _)| name == "0.mid")
        .expect("the menu track");
    let song = stalker_audio::midi::parse(bytes).expect("menu music parses");
    let pcm = stalker_audio::synth::render(&song);
    let peak = pcm
        .iter()
        .fold(0.0f32, |peak, &sample| peak.max(sample.abs()));
    assert!(
        peak <= 0.9 + f32::EPSILON,
        "the renderer peak-limits to 0.9, measured {peak}"
    );
    let gain = stalker_audio::tracks::gain_for_level(stalker_audio::tracks::MENU_MUSIC_LEVEL);
    let clipped = pcm
        .iter()
        .filter(|sample| (*sample * gain).abs() > 1.0)
        .count();
    assert_eq!(
        clipped,
        0,
        "nothing clips at the recovered level (peak {:.3} after gain {gain})",
        peak * gain
    );
}

/// The rendered menu track's loudness, pinned in both directions.
///
/// The clipping test above bounds only the *peak*, and the renderer
/// peak-limits to 0.9 by construction -- so it passes unchanged even if a
/// synth or gain change doubles how loud the track actually sounds.
/// Loudness is average energy, not peak, so this pins RMS instead: the
/// playtest complaint that started this was "too loud", and a limiter makes
/// exactly that regression invisible to a peak check.
///
/// The renderer is deterministic (the baseline test above asserts it renders
/// identically twice), so the band is tight. It is two-sided on purpose: a
/// change that silences the track is as much a regression as one that blows
/// it up.
#[test]
fn the_menu_track_holds_its_measured_loudness() {
    let jar = originals_dir().join("nokia-n70_ru.jar");
    if !jar.exists() {
        return;
    }
    let entries = jar_entries(&jar, &["0.mid"]);
    let (_, bytes) = entries
        .iter()
        .find(|(name, _)| name == "0.mid")
        .expect("the menu track");
    let song = stalker_audio::midi::parse(bytes).expect("menu music parses");
    let pcm = stalker_audio::synth::render(&song);
    assert!(!pcm.is_empty(), "the menu track renders samples");
    let rms = (pcm
        .iter()
        .map(|&sample| f64::from(sample) * f64::from(sample))
        .sum::<f64>()
        / pcm.len() as f64)
        .sqrt();
    // Measured on the recovered `0.mid` through the shipped synthesizer:
    // 0.154696. The +/-5% band absorbs float summation order across targets
    // while still failing any real timbre or level change.
    //
    // This pin has moved twice, both times for a reviewed change. It was
    // 0.189721 when the voices were naive oscillators; band-limiting them and
    // normalizing to a target RMS of 0.16 with a soft knee brought it to
    // 0.150340, about two decibels quieter, which answered a playtest
    // complaint that the menu music was too loud. Replacing those oscillators
    // with per-family band-limited wavetables and a moving filter moved it to
    // 0.155097, a rise of 3.2%.
    //
    // That rise is not a level change. Both renderers normalize to the same
    // 0.16 target before the soft knee and both are stopped by the same
    // ceiling, so both peak at 0.899; what moved is how much the knee takes
    // back. The wavetable voices reach past the knee less often — 14,972
    // samples against the old 18,338, because the moving filter rolls off
    // the harmonics that used to stack into sharp excursions — so less is
    // rounded off and the average lands higher.
    //
    // The crest factor therefore *falls* slightly, from 5.99 to 5.81, since
    // the peak is pinned by the ceiling while the average rose. That is the
    // opposite of what a louder-sounding master would show, and it is worth
    // stating plainly rather than dressing the change up as extra dynamics.
    assert!(
        (0.1470..=0.1624).contains(&rms),
        "menu track RMS drifted to {rms:.6} (pinned at 0.154696 +/-5%); \
         re-measure and update this bound only with the change reviewed"
    );
    // The loudness ceiling the host actually plays at. Independent of the
    // pin above: whatever the synth does, the menu balance must not exceed it.
    let gain = f64::from(stalker_audio::tracks::gain_for_level(
        stalker_audio::tracks::MENU_MUSIC_LEVEL,
    ));
    let played = rms * gain;
    assert!(
        played <= 0.20,
        "the menu track plays at RMS {played:.6} after gain {gain}, over the 0.20 ceiling"
    );
    // Crest factor: peak-limiting alone must not be doing the work. A track
    // squashed flat against the limiter would show a crest near 1.
    let peak = f64::from(
        pcm.iter()
            .fold(0.0f32, |peak, &sample| peak.max(sample.abs())),
    );
    let crest = peak / rms;
    assert!(
        crest > 3.0,
        "crest factor {crest:.2}: the track reads as limiter-squashed, not dynamic"
    );
}

/// Every recovered AMR payload, decoded and checked against the 3GPP
/// fixed-point reference decoder sample for sample.
///
/// AMR-NB is one of the rare formats where an exact oracle exists. The codec
/// is *specified* as fixed-point integer arithmetic in 3GPP TS 26.073, so
/// two conformant decoders do not merely sound alike, they agree bit for
/// bit. That makes "close enough" the wrong bar here, and it is not the bar
/// this test sets.
///
/// The pins below are sha256 digests of the reference decoder's output, one
/// per unique payload, produced by opencore-amrnb 0.1.6 -- PacketVideo's
/// fixed-point decoder derived from the 3GPP TS 26.073 reference source and
/// the implementation behind most of the world's AMR playback. Source
/// tarball sha256
/// `483eb4061088e2b34b358e47540b5d495a96cd468e361050fae615b1809dc4a1`,
/// packaged as `opencore-amr` in the dev shell. `crates/stalker-audio/src/amr/mr122.rs`
/// names the one place opencore itself may part company with the literal
/// 3GPP source.
/// `just amr-oracle-check` rebuilds those digests from the reference,
/// re-runs the comparison sample by sample, and fails if a pin here has
/// drifted from what the reference produces. The pins are therefore
/// evidence, not assertion; this test is the copy that runs without the C
/// library present, as part of the plain `cargo test --workspace`.
///
/// Note what a digest buys and what it does not: it proves our samples are
/// the reference's samples, and it cannot be satisfied by a decoder that
/// merely produces plausible speech. A single wrong table entry, a single
/// misplaced saturation, changes it.
///
/// The sweep covers every `.amr` entry in every surviving distribution,
/// including the jars nested inside the packaged `.zip` releases — 53
/// entries that reduce to five unique payloads. Both counts are asserted, so
/// a corpus that grows or a sweep that silently stops finding files fails
/// here.
#[test]
fn every_recovered_amr_payload_decodes_bit_exactly_against_the_reference() {
    /// `(payload sha256, frames, sha256 of the reference decoder's PCM)`.
    const REFERENCE: [(&str, usize, &str); 5] = [
        (
            "9ba0b447d45bf4109da4287a00ad34b0b6ca9ca2440ffdb7f8c85388fb00d4a7",
            27,
            "e664595938161ccf972a0ae4b98fab54fa4ca909b16a975cef0c34afa18db701",
        ),
        (
            "9eb492b8338c1c7f271738e9be8c557c3e1e1ce4fccb7d5b6c12700952f84f4a",
            16,
            "8b00918012979d253e2c05c464e13dcc1d120edd9d25d274106bb5750dcbb0e4",
        ),
        (
            "5190fd725f8c79af072b0b8049ad92ec6fcf060718992ea557ac846889c850e1",
            5,
            "1c658ee99fcd6167148c5b83832badb95aa2579de24384f5e88d6157a1babb00",
        ),
        (
            "baca58c42d3f2406fb0a134b65959f0a45a8e41af1564d513e9e9335b0806c1e",
            19,
            "840d8d5e43887877bb2286212dd7c5c966257892a5d69dabcafb8b3050aa7296",
        ),
        (
            "8b3d1f2e223ba5d29e4618d9bc3cd73386ed7fa5b40750ce05623c9dc0dbf190",
            54,
            "70cad2a29198fc8fe9dddb43743ed77f185482f5a4a94fc64bfddc33ac7c75d1",
        ),
    ];

    let originals = originals_dir();
    if !originals.exists() {
        eprintln!("corpus absent; skipping the AMR reference comparison");
        return;
    }
    let entries = every_amr_entry(&originals);
    assert_eq!(
        entries.len(),
        53,
        "the sweep found {} AMR entries, not the recovered 53",
        entries.len()
    );

    let mut covered: BTreeSet<&str> = BTreeSet::new();
    for (label, bytes) in &entries {
        let digest = hex_sha256(bytes);
        let expected = REFERENCE
            .iter()
            .find(|(payload, _, _)| *payload == digest)
            .unwrap_or_else(|| {
                panic!("{label}: unrecognised AMR payload {digest}; the corpus gained a blob")
            });
        covered.insert(expected.0);

        let track = stalker_audio::amr::parse(bytes).unwrap_or_else(|e| panic!("{label}: {e}"));
        assert_eq!(track.frames.len(), expected.1, "{label} frame count");
        assert_eq!(
            track.uniform_mode(),
            Some(stalker_audio::amr::MR122),
            "{label} is all-MR122"
        );

        let pcm = track.decode().unwrap_or_else(|e| panic!("{label}: {e}"));
        assert_eq!(
            pcm.len(),
            expected.1 * 160,
            "{label}: 160 samples per 20 ms frame"
        );
        let mut octets = Vec::with_capacity(pcm.len() * 2);
        for sample in &pcm {
            octets.extend_from_slice(&sample.to_le_bytes());
        }
        assert_eq!(
            hex_sha256(&octets),
            expected.2,
            "{label}: decoded PCM differs from the 3GPP reference decoder"
        );
    }
    assert_eq!(
        covered.len(),
        REFERENCE.len(),
        "the sweep exercised {} of the {} unique payloads",
        covered.len(),
        REFERENCE.len()
    );
}

/// Decoding is deterministic and stateless between tracks.
///
/// The decoder carries filter memory, a pitch history, and a gain predictor
/// across frames *within* a track. If any of that leaked between tracks the
/// second shot fired would not match the first, which is the kind of defect
/// a single-track test cannot see.
#[test]
fn decoding_is_repeatable_and_carries_no_state_between_tracks() {
    let jar = originals_dir().join("nokia-n70_ru.jar");
    if !jar.exists() {
        eprintln!("corpus absent; skipping the AMR determinism check");
        return;
    }
    let entries = jar_entries(&jar, &[".amr"]);
    assert_eq!(entries.len(), 5);
    let tracks: Vec<_> = entries
        .iter()
        .map(|(_, bytes)| stalker_audio::amr::parse(bytes).expect("parses"))
        .collect();

    let first: Vec<Vec<i16>> = tracks
        .iter()
        .map(|t| t.decode().expect("decodes"))
        .collect();
    // Decode them again in the opposite order: a shared or leaked decoder
    // state would show up as a different result for the same input.
    let mut second: Vec<Vec<i16>> = tracks
        .iter()
        .rev()
        .map(|t| t.decode().expect("decodes"))
        .collect();
    second.reverse();
    assert_eq!(first, second, "decode order changed the samples");

    // The tracks are distinct sounds, so a bug that returned the same buffer
    // for every input would not pass unnoticed.
    assert_ne!(first[0], first[1]);
    assert!(first.iter().all(|pcm| pcm.iter().any(|&s| s != 0)));
}

/// A mode outside the corpus is refused by name, not silently substituted.
#[test]
fn a_frame_type_outside_the_corpus_is_rejected_loudly() {
    // A well formed container holding one SID (comfort noise) frame.
    let mut blob = stalker_audio::amr::MAGIC.to_vec();
    blob.push((8 << 3) | 0x04);
    blob.extend_from_slice(&[0u8; 5]);
    let track = stalker_audio::amr::parse(&blob).expect("the container is valid");
    let error = track.decode().expect_err("SID is not decoded");
    assert_eq!(
        error,
        stalker_audio::amr::AmrError::UnsupportedMode {
            frame: 0,
            frame_type: 8
        }
    );
    // The message names the frame type and the one mode that is implemented.
    let rendered = error.to_string();
    assert!(rendered.contains("frame type 8"), "{rendered}");
    assert!(rendered.contains("12.2 kbit/s"), "{rendered}");
}

/// The decoder cannot panic on arbitrary payload bytes.
///
/// The container parser rejects malformed framing, but a frame that parses
/// still hands 31 arbitrary octets to the speech decoder, where the codebook
/// indices, the pitch lag, and the LSF quantiser all become array subscripts.
/// This drives every one of them with adversarial content.
#[test]
fn arbitrary_payload_bytes_decode_without_panicking() {
    let mut state: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for round in 0..256 {
        let mut blob = stalker_audio::amr::MAGIC.to_vec();
        for _ in 0..8 {
            blob.push((7 << 3) | 0x04);
            for octet in 0..31 {
                // Alternate between saturated and pseudo-random payloads:
                // all-ones drives the quantiser indices to their maxima.
                let byte = match round % 4 {
                    0 => 0xff,
                    1 => 0x00,
                    2 => ((next() >> (octet % 32)) & 0xff) as u8,
                    _ => (next() & 0xff) as u8,
                };
                blob.push(byte);
            }
        }
        let track = stalker_audio::amr::parse(&blob).expect("the container is well formed");
        let pcm = track.decode().expect("MR122 frames decode");
        assert_eq!(pcm.len(), 8 * 160);
    }
}

/// Collects every `.amr` entry in every surviving distribution, including the
/// jars packaged inside the `.zip` releases.
fn every_amr_entry(originals: &std::path::Path) -> Vec<(String, Vec<u8>)> {
    let mut archives: Vec<PathBuf> = std::fs::read_dir(originals)
        .expect("originals directory lists")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| {
                    extension.eq_ignore_ascii_case("jar") || extension.eq_ignore_ascii_case("zip")
                })
        })
        .collect();
    archives.sort();

    let mut collected = Vec::new();
    for archive in &archives {
        let label = archive.file_name().unwrap().to_string_lossy().to_string();
        let is_zip = archive
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("zip"));
        if is_zip {
            // A packaged release: the jar sits inside, and the audio inside
            // that.
            for (inner_name, inner_bytes) in jar_entries(&archive.clone(), &[".jar"]) {
                for (name, bytes) in zip_entries_from_bytes(&inner_bytes, &[".amr"]) {
                    collected.push((format!("{label}!{inner_name}!{name}"), bytes));
                }
            }
        } else {
            for (name, bytes) in jar_entries(&archive.clone(), &[".amr"]) {
                collected.push((format!("{label}!{name}"), bytes));
            }
        }
    }
    collected
}

fn zip_entries_from_bytes(bytes: &[u8], suffixes: &[&str]) -> Vec<(String, Vec<u8>)> {
    let cursor = std::io::Cursor::new(bytes);
    let mut archive = zip::ZipArchive::new(cursor).expect("nested archive is a zip");
    let mut entries = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).expect("nested entry reads");
        let name = entry.name().to_owned();
        if suffixes.iter().any(|suffix| name.ends_with(suffix)) {
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).expect("nested entry bytes");
            entries.push((name, bytes));
        }
    }
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    entries
}

fn hex_sha256(bytes: &[u8]) -> String {
    use sha2::Digest;
    let digest = sha2::Sha256::digest(bytes);
    digest.iter().map(|octet| format!("{octet:02x}")).collect()
}
