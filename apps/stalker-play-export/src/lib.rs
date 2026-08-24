//! Builds the deployable play content: an unpacked directory tree.
//!
//! The website's `/play/` page runs the recovered game, so the content has to
//! ship with the site rather than being uploaded by the visitor. That makes
//! this a *third* packaging profile beside the encyclopedia's `full` and
//! `safe`, with its own rule about what may go in:
//!
//! > The play profile carries exactly the members the engine reads to run the
//! > game, and nothing else.
//!
//! That rule is an allowlist, not a subtraction, and it is enforced here by
//! [`RUNTIME_MEMBERS`] plus a load check over the result. Two consequences are
//! worth naming:
//!
//!   * the original Java classes and `META-INF/` do not ship. The runtime is
//!     the Rust engine; the 2007 program is research material, and the
//!     encyclopedia's `full` profile is where it stays. This is also most of
//!     the size saving.
//!   * no research artifact ships: no placement manifest, no derived museum
//!     media, no per-resource provenance JSON, no catalog. Those belong to the
//!     `full` profile, which the safe-profile verifier already keeps out of a
//!     deployable tree.
//!
//! The result is a plain tree of files, not an archive. The page fetches the
//! members it needs out of it; nothing unpacks anything at run time, and the
//! game is not shipped as a renamed JAR.
//!
//! Beside the game data the tree carries a `languages/` directory — one
//! subdirectory per language, holding that language's manifest and its `d`
//! pack — and a `pages/` directory of the reading tables those manifests
//! resolve against. Which languages there are is decided by the authored tree
//! in `stalker-content`, discovered by reading it; this file names none.
//!
//! The packs of the languages the original never shipped are *generated here,
//! at build time*, out of `_originals`: the recovered atlas has no cell for
//! the letters a translated language needs, so
//! `stalker_content::generate_font_pack` cuts a whole new font resource per
//! language from recovered pixels and encodes that language's catalog against
//! it. The faces contain recovered pixels, which is exactly why they are
//! built rather than committed.

use std::collections::{BTreeMap, HashMap};
use std::io::{Cursor, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};

use sha2::{Digest, Sha256};
use stalker_content::{
    AuthoredLanguages, CodePages, ContentDatabase, FontDonors, Language, LanguageSet,
};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// The one recovered build whose higher-detail character artwork replaces the
/// N70 `pers.m3g` body meshes. This is an asset donor, not a runtime profile:
/// levels, gameplay, cameras, and object identities still come from N70.
pub const SONY_CHARACTER_ARCHIVE: &str = "sony-ericsson-k750_ru.jar";
pub const SONY_CHARACTER_ROOT: &str = "ported/sony-k750";
pub const SONY_CHARACTER_MEMBERS: [&str; 11] = [
    "ported/sony-k750/pers_bandit.mbac",
    "ported/sony-k750/pers_killer.mbac",
    "ported/sony-k750/pers_stalker.mbac",
    "ported/sony-k750/pers_soldier.mbac",
    "ported/sony-k750/weap_AK74.mbac",
    "ported/sony-k750/weap_groza.mbac",
    "ported/sony-k750/weap_l85.mbac",
    "ported/sony-k750/anim_pers.mtra",
    "ported/sony-k750/anim_weap.mtra",
    "ported/sony-k750/t2.png",
    "ported/sony-k750/t3.png",
];

/// Browser-ready renders of every sound the web game can play. Original
/// MIDI, AMR, and authored WAV sources remain authoritative outside the
/// deployable tree; the browser receives only Ogg Opus derivatives.
pub use stalker_audio::browser::{
    is_preprocessed_audio_member, DEATH_MUSIC_AUDIO_MEMBER, EASTER_EGG_AUDIO_MEMBER,
    EFFECT_AUDIO_MEMBERS, GEIGER_CLICK_AUDIO_MEMBER, HAZARD_AUDIO_MEMBERS, MENU_AUDIO_MEMBERS,
    ZONE_BUZZ_AUDIO_MEMBER,
};

// The synthesized score has bright, sustained harmonics. Twelve-kilobit Opus
// makes those tones warble even though speech-like AMR effects remain clean at
// a similar rate. Forty-eight kilobits is still a small boot asset and keeps
// the preprocessed loop perceptually intact.
const MENU_AUDIO_BITRATE: &str = "48k";
const EFFECT_AUDIO_BITRATE: &str = "16k";
const HAZARD_AUDIO_BITRATE: &str = "24k";
// The hidden track is a full-band guitar recording, not the sparse synthesized
// menu score. Ten-kilobit Opus audibly smeared its attacks and high end.
const EASTER_EGG_AUDIO_BITRATE: &str = "20k";

/// Every member class the engine reads to run the game.
///
/// `d` is the bootstrap data pack (fonts, text, sprite and composite tables),
/// `g2d` is the packed HUD image stream, `objects` the level object registry,
/// and the rest the models, textures and audio the levels and chrome name.
/// The `l<n>` match identifies archive evidence only long enough to replace it
/// with the compiled repository sources. Anything else in the archive is not
/// loaded by any production path in `stalker-content`, `stalker-scene` or
/// `stalker-present`.
const RUNTIME_MEMBERS: &[MemberRule] = &[
    MemberRule::Exact("d"),
    MemberRule::Exact("g2d"),
    MemberRule::Exact("objects"),
    MemberRule::LevelIndex,
    MemberRule::Suffix(".m3g"),
    MemberRule::Suffix(".z1"),
    MemberRule::Suffix(".png"),
    MemberRule::Suffix(".bmp"),
    MemberRule::Suffix(".mbac"),
    MemberRule::Suffix(".mtra"),
];

enum MemberRule {
    Exact(&'static str),
    Suffix(&'static str),
    /// `l0` .. `l99`: recovered level evidence, replaced by source compilation.
    LevelIndex,
}

impl MemberRule {
    fn matches(&self, name: &str) -> bool {
        match self {
            Self::Exact(exact) => name == *exact,
            Self::Suffix(suffix) => name.ends_with(suffix),
            Self::LevelIndex => name.strip_prefix('l').is_some_and(|digits| {
                !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
            }),
        }
    }
}

pub fn is_runtime_member(name: &str) -> bool {
    RUNTIME_MEMBERS.iter().any(|rule| rule.matches(name))
}

/// The directory the members live in, under the output root. The manifest
/// sits beside it, so the page has one file to fetch before it knows the rest.
pub const CONTENT_DIR: &str = "content";
/// The manifest the page fetches first.
pub const MANIFEST_FILE: &str = "manifest.json";

/// The archive the tree is built from: the language the authored tree calls
/// the baseline reads its pixels out of it.
pub fn baseline_archive(languages: &LanguageSet) -> Result<&str> {
    Ok(languages
        .baseline()
        .ok_or("the authored language tree names no baseline")?
        .source_archive())
}

#[derive(serde::Serialize)]
pub struct PlayManifest {
    /// The directory the members live in, relative to this manifest.
    pub content: String,
    /// The fingerprint of the whole member set, as the engine computes it.
    pub content_sha256: String,
    pub content_bytes: u64,
    /// The archive the game members came from.
    pub source_archive: String,
    /// The level a fresh campaign opens, in the recovered new-game flow.
    pub new_game_level: String,
    /// Every member, in the order the page may fetch them.
    pub members: Vec<ManifestMember>,
    /// The languages the tree offers, in the order the selector cycles them.
    pub languages: Vec<ManifestLanguage>,
    /// The reading tables the manifests resolve against.
    pub pages: Vec<String>,
}

#[derive(serde::Serialize)]
pub struct ManifestMember {
    pub path: String,
    pub bytes: usize,
    pub sha256: String,
    /// The recovered 2D chrome needs this member before the resident level.
    /// Everything else may continue fetching while the player uses the menu.
    pub boot: bool,
}

/// The smallest complete input to `ChromePack`: presentation tables, packed
/// HUD sprites, standalone chrome images, and the language tree they resolve.
pub fn is_boot_member(name: &str) -> bool {
    matches!(
        name,
        "d" | "g2d"
            | "fr_game.png"
            | "lock.png"
            | "dmgL.png"
            | "wm.png"
            | "antirad.png"
            | "definitions.toml"
    ) || (is_preprocessed_audio_member(name) && name != DEATH_MUSIC_AUDIO_MEMBER)
        || name
            .strip_prefix('i')
            .and_then(|name| name.strip_suffix(".png"))
            .is_some_and(|digits| {
                !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
            })
        || name.starts_with("languages/")
        || name.starts_with("pages/")
}

/// One language as the page sees it.
///
/// Provenance rides along rather than being inferred from the tag: `text` says
/// whether the words are the original build's own or a translation of them,
/// `reviewed` says whether anyone has signed the translation off, and
/// `source_archive` names the build the pixels came from.
#[derive(serde::Serialize)]
pub struct ManifestLanguage {
    pub tag: String,
    pub settings: stalker_content::SettingsLabels,
    pub help: stalker_content::HelpLabels,
    pub code: String,
    pub order: i64,
    pub default: bool,
    pub baseline: bool,
    pub pack: String,
    pub page: String,
    pub text: String,
    pub source_archive: String,
    pub reviewed: bool,
    /// Whether the shipped pack is a cut face rather than a recovered one.
    pub generated: bool,
    pub bytes: usize,
    pub sha256: String,
    /// How many cells the cut face has, and how many are new artwork rather
    /// than recovered pixels. Absent for a carried pack.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub glyphs: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_artwork: Option<usize>,
}

fn read_archive(originals: &Path, archive: &str) -> Result<BTreeMap<String, Vec<u8>>> {
    let bytes =
        std::fs::read(originals.join(archive)).map_err(|error| format!("{archive}: {error}"))?;
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes))?;
    let mut members = BTreeMap::new();
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index)?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().trim_start_matches('/').to_owned();
        let mut data = Vec::with_capacity(entry.size() as usize);
        entry.read_to_end(&mut data)?;
        members.insert(name, data);
    }
    Ok(members)
}

fn mascot_texture_png(data: &[u8], name: &str) -> Result<Vec<u8>> {
    let texture = stalker_formats::mascot::parse_texture(data)
        .map_err(|error| format!("{SONY_CHARACTER_ARCHIVE}:{name}: {error}"))?;
    let mut colors = BTreeMap::<[u8; 4], u8>::new();
    let mut indices = Vec::with_capacity((texture.width * texture.height) as usize);
    for pixel in texture.rgba.chunks_exact(4) {
        let color = [pixel[0], pixel[1], pixel[2], pixel[3]];
        let next = colors.len();
        let index = if let Some(index) = colors.get(&color) {
            *index
        } else {
            let index = u8::try_from(next).map_err(|_| {
                format!("{SONY_CHARACTER_ARCHIVE}:{name}: more than 256 palette colors")
            })?;
            colors.insert(color, index);
            index
        };
        indices.push(index);
    }
    let mut palette = vec![0; colors.len() * 3];
    let mut transparency = vec![255; colors.len()];
    for (color, index) in colors {
        let index = usize::from(index);
        palette[index * 3..index * 3 + 3].copy_from_slice(&color[..3]);
        transparency[index] = color[3];
    }
    let mut output = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut output, texture.width, texture.height);
        encoder.set_color(png::ColorType::Indexed);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_palette(palette);
        encoder.set_trns(transparency);
        encoder.write_header()?.write_image_data(&indices)?;
    }
    Ok(output)
}

fn add_sony_character_port(
    donor: &BTreeMap<String, Vec<u8>>,
    members: &mut BTreeMap<String, Vec<u8>>,
) -> Result<()> {
    for source_name in [
        "pers_bandit.mbac",
        "pers_killer.mbac",
        "pers_stalker.mbac",
        "pers_soldier.mbac",
        "weap_AK74.mbac",
        "weap_groza.mbac",
        "weap_l85.mbac",
        "anim_pers.mtra",
        "anim_weap.mtra",
    ] {
        let bytes = donor
            .get(source_name)
            .ok_or_else(|| format!("{SONY_CHARACTER_ARCHIVE} has no required `{source_name}`"))?;
        members.insert(
            format!("{SONY_CHARACTER_ROOT}/{source_name}"),
            bytes.clone(),
        );
    }
    for source_name in ["t2.bmp", "t3.bmp"] {
        let bytes = donor
            .get(source_name)
            .ok_or_else(|| format!("{SONY_CHARACTER_ARCHIVE} has no required `{source_name}`"))?;
        let stem = source_name.trim_end_matches(".bmp");
        members.insert(
            format!("{SONY_CHARACTER_ROOT}/{stem}.png"),
            mascot_texture_png(bytes, source_name)?,
        );
    }
    Ok(())
}

fn wav_bytes(samples: &[f32], sample_rate: u32) -> Vec<u8> {
    let data_length = (samples.len() * 2) as u32;
    let mut bytes = Vec::with_capacity(44 + samples.len() * 2);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_length).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&sample_rate.to_le_bytes());
    bytes.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_length.to_le_bytes());
    for sample in samples {
        let pcm = (sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16;
        bytes.extend_from_slice(&pcm.to_le_bytes());
    }
    bytes
}

fn encode_pcm_audio(
    samples: Vec<f32>,
    sample_rate: u32,
    cache_key: String,
    source: &str,
    bitrate: &str,
) -> Result<Vec<u8>> {
    static CACHE: OnceLock<Mutex<BTreeMap<String, Vec<u8>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(BTreeMap::new()));
    // Corpus tests build the same tree in parallel. Keep the first render
    // behind this process-local lock so they do not launch one synthesizer
    // and encoder apiece for identical source bytes.
    let mut cached = cache.lock().expect("browser audio cache lock");
    if let Some(encoded) = cached.get(&cache_key).cloned() {
        return Ok(encoded);
    }
    let wav = wav_bytes(&samples, sample_rate);
    let mut child = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-i",
            "pipe:0",
            "-map_metadata",
            "-1",
            "-c:a",
            "libopus",
            "-b:a",
            bitrate,
            "-vbr",
            "constrained",
            "-fflags",
            "+bitexact",
            "-serial_offset",
            "0",
            "-f",
            "ogg",
            "pipe:1",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("{source}: cannot start ffmpeg: {error}"))?;
    let mut stdin = child.stdin.take().expect("piped ffmpeg stdin");
    // Read ffmpeg's stdout while its stdin is still being supplied. Waiting
    // until the multi-megabyte WAV has been written can deadlock once the
    // much smaller Ogg output fills the operating-system pipe.
    let writer = std::thread::spawn(move || stdin.write_all(&wav));
    let output = child
        .wait_with_output()
        .map_err(|error| format!("{source}: cannot wait for ffmpeg: {error}"))?;
    writer
        .join()
        .map_err(|_| format!("{source}: ffmpeg input writer panicked"))?
        .map_err(|error| {
            format!("{source}: cannot send synthesized menu audio to ffmpeg: {error}")
        })?;
    if !output.status.success() {
        return Err(format!(
            "{source}: Opus encoding failed with {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }
    if output.stdout.is_empty() {
        return Err(format!("{source}: Opus encoding produced an empty file").into());
    }
    cached.insert(cache_key, output.stdout.clone());
    Ok(output.stdout)
}

fn encode_menu_audio(midi: &[u8], source: &str) -> Result<Vec<u8>> {
    let song = stalker_audio::midi::parse(midi)
        .map_err(|error| format!("{source}: cannot parse menu MIDI: {error}"))?;
    encode_pcm_audio(
        stalker_audio::synth::render(&song),
        stalker_audio::synth::SAMPLE_RATE,
        format!("menu-{MENU_AUDIO_BITRATE}:{}", digest(midi)),
        source,
        MENU_AUDIO_BITRATE,
    )
}

fn add_browser_audio(
    baseline_archive: &str,
    source: &BTreeMap<String, Vec<u8>>,
    sony: &BTreeMap<String, Vec<u8>>,
    members: &mut BTreeMap<String, Vec<u8>>,
) -> Result<()> {
    let variants = [
        (
            MENU_AUDIO_MEMBERS[0],
            baseline_archive,
            source
                .get("0.mid")
                .ok_or_else(|| format!("{baseline_archive} has no required `0.mid`"))?,
        ),
        (
            MENU_AUDIO_MEMBERS[1],
            SONY_CHARACTER_ARCHIVE,
            sony.get("0.mid")
                .ok_or_else(|| format!("{SONY_CHARACTER_ARCHIVE} has no required `0.mid`"))?,
        ),
    ];
    for (target, archive, midi) in variants {
        members.insert(target.to_owned(), encode_menu_audio(midi, archive)?);
    }
    for (track, target) in stalker_audio::tracks::TrackId::ALL
        .into_iter()
        .skip(1)
        .zip(EFFECT_AUDIO_MEMBERS)
    {
        let original = source.get(track.archive_asset()).ok_or_else(|| {
            format!(
                "{baseline_archive} has no required `{}`",
                track.archive_asset()
            )
        })?;
        let samples = stalker_audio::amr::parse(original)
            .and_then(|parsed| parsed.decode_f32())
            .map_err(|error| {
                format!(
                    "{baseline_archive}/{} cannot be decoded: {error}",
                    track.archive_asset()
                )
            })?;
        members.insert(
            target.to_owned(),
            encode_pcm_audio(
                samples,
                stalker_audio::amr::SAMPLE_RATE,
                format!("effect:{}", digest(original)),
                track.archive_asset(),
                EFFECT_AUDIO_BITRATE,
            )?,
        );
    }
    for (target, decoded) in [
        (
            ZONE_BUZZ_AUDIO_MEMBER,
            stalker_audio::hazard::zone_buzz_samples(),
        ),
        (
            GEIGER_CLICK_AUDIO_MEMBER,
            stalker_audio::hazard::geiger_click_samples(),
        ),
    ] {
        let (samples, sample_rate) = decoded.map_err(|error| format!("{target}: {error}"))?;
        members.insert(
            target.to_owned(),
            encode_pcm_audio(
                samples,
                sample_rate,
                format!("hazard-v1-{HAZARD_AUDIO_BITRATE}:{target}"),
                target,
                HAZARD_AUDIO_BITRATE,
            )?,
        );
    }
    let (clip, sample_rate) = stalker_audio::easter_egg::clip_samples()
        .map_err(|error| format!("menu easter-egg WAV: {error}"))?;
    members.insert(
        EASTER_EGG_AUDIO_MEMBER.to_owned(),
        encode_pcm_audio(
            clip,
            sample_rate,
            "menu-easter-egg-v2-20k".to_owned(),
            "menu easter-egg WAV",
            EASTER_EGG_AUDIO_BITRATE,
        )?,
    );
    let (death_music, sample_rate) = stalker_audio::death_music::samples()
        .map_err(|error| format!("death-music WAV: {error}"))?;
    members.insert(
        DEATH_MUSIC_AUDIO_MEMBER.to_owned(),
        encode_pcm_audio(
            death_music,
            sample_rate,
            "death-music-v1-20k".to_owned(),
            "death-music WAV",
            EASTER_EGG_AUDIO_BITRATE,
        )?,
    );
    Ok(())
}

pub fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The finished tree: the members the page fetches and the manifest beside
/// them.
pub struct PlayTree {
    /// Member name to bytes. The names are exactly what the engine asks for,
    /// and the paths under [`CONTENT_DIR`] are exactly the names.
    pub members: BTreeMap<String, Vec<u8>>,
    pub manifest: PlayManifest,
    /// Members of the source archive the allowlist left behind.
    pub dropped: Vec<String>,
}

/// Builds the play tree from the recovered archives in `originals`.
///
/// Every check the deployable content has to pass runs here rather than in the
/// CLI, so the gate beside this crate exercises the same path the site build
/// does.
pub fn build_tree(originals: &Path) -> Result<PlayTree> {
    let pages = CodePages::recovered()?;
    let authored = AuthoredLanguages::read(&stalker_content::authored_languages_dir(), &pages)?;
    build_tree_from(originals, &authored)
}

/// The deployable tree with some members replaced.
///
/// The overrides join the member set before the import check and before the
/// fingerprint, so a replaced member is proven to load exactly as a recovered
/// one is, and a save taken against the result carries a fingerprint that
/// matches it. Used by the playtest fixtures, which ship their generated map
/// in a content tree of their own rather than in the deployable game.
pub fn build_tree_with_overrides(
    originals: &Path,
    overrides: &BTreeMap<String, Vec<u8>>,
) -> Result<PlayTree> {
    let pages = CodePages::recovered()?;
    let authored = AuthoredLanguages::read(&stalker_content::authored_languages_dir(), &pages)?;
    build_tree_from_with_overrides(originals, &authored, overrides)
}

/// Builds the play tree from a named authored language tree.
///
/// The tree is a parameter rather than a constant so a gate can hand it a
/// directory with a language added or removed and watch the offer follow,
/// which is the whole claim this design makes.
pub fn build_tree_from(originals: &Path, authored: &AuthoredLanguages) -> Result<PlayTree> {
    build_tree_from_with_overrides(originals, authored, &BTreeMap::new())
}

/// [`build_tree_from`] with some members replaced; see
/// [`build_tree_with_overrides`].
pub fn build_tree_from_with_overrides(
    originals: &Path,
    authored: &AuthoredLanguages,
    overrides: &BTreeMap<String, Vec<u8>>,
) -> Result<PlayTree> {
    let languages = authored.set();
    let baseline = baseline_archive(languages)?.to_owned();
    let source = read_archive(originals, &baseline)?;
    let mut members: BTreeMap<String, Vec<u8>> = source
        .iter()
        .filter(|(name, _)| is_runtime_member(name))
        .map(|(name, data)| (name.clone(), data.clone()))
        .collect();
    if members.is_empty() {
        return Err(format!("{baseline} holds no runtime members").into());
    }
    // The modern game's levels are repository-owned source. Recovered level
    // blobs remain evidence for the museum and oracles, but they are not an
    // input to the playable tree and no exporter pass mutates them into the
    // game we mean to ship.
    members.extend(
        stalker_content::compile_shipped_levels()
            .map_err(|error| format!("repository level sources: {error}"))?,
    );
    // The shipped game's data set travels as its own member: the tree, not a
    // policy flag, is what makes a session the shipped game. A content
    // source without this member — the raw JAR, museum and oracle input —
    // runs on the embedded recovered set.
    members.insert(
        stalker_content::DEFINITIONS_MEMBER.to_owned(),
        stalker_content::SHIPPED_DEFINITIONS_SOURCE
            .as_bytes()
            .to_vec(),
    );
    let sony = read_archive(originals, SONY_CHARACTER_ARCHIVE)?;
    add_sony_character_port(&sony, &mut members)?;
    add_browser_audio(&baseline, &source, &sony, &mut members)?;

    // The reading tables. They travel with the content because the runtime
    // resolves a language's manifest against them, and a compiled-in copy
    // would be a second owner of the same fact.
    for (name, page) in authored.pages().iter() {
        members.insert(CodePages::member(name), page.write().into_bytes());
    }

    // The recovered `d` packs every language reads its cells out of, keyed by
    // archive so the cutter and the carried packs share one read.
    let mut donor_data_packs: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for archive in FontDonors::required_archives(languages) {
        let pack = if archive == baseline {
            source
                .get("d")
                .ok_or_else(|| format!("{baseline} has no `d`"))?
                .clone()
        } else {
            read_archive(originals, &archive)?
                .get("d")
                .ok_or_else(|| format!("{archive} has no `d`"))?
                .clone()
        };
        donor_data_packs.insert(archive, pack);
    }
    let donors = FontDonors::read(&FontDonors::required_archives(languages), &|archive| {
        donor_data_packs.get(archive).cloned()
    })?;

    let mut manifest_languages = Vec::new();
    for language in languages.iter() {
        let mut shipped_language = language.clone();
        let (pack, glyphs, new_artwork) = if language.is_generated() {
            let catalog = authored.catalog(&language.tag)?.ok_or_else(|| {
                format!("{}: a translated language needs a catalog", language.tag)
            })?;
            let generated = stalker_content::generate_font_pack(
                language,
                Some(&catalog),
                &donors,
                authored.pages(),
            )?;
            shipped_language = stalker_content::with_generated_font_page(language, &generated.font);
            members.insert(
                CodePages::member(&shipped_language.font.page_name),
                shipped_language.font.page.write().into_bytes(),
            );
            (
                generated.bytes,
                Some(generated.font.glyph_count()),
                Some(generated.font.new_artwork()),
            )
        } else {
            let archive = language
                .text_archive()
                .ok_or_else(|| format!("{}: recovered words need an archive", language.tag))?;
            let recovered = donor_data_packs
                .get(archive)
                .ok_or_else(|| format!("{archive}: no `d` was read"))?
                .clone();
            let parsed = stalker_formats::data_pack::parse(&recovered)
                .map_err(|error| format!("{archive}: {error}"))?;
            let corrected = stalker_content::apply_text_overrides(language, &parsed)?;
            let pack = stalker_formats::data_pack::write(&corrected);
            check_recovered_pack(language, &pack)?;
            (pack, None, None)
        };
        manifest_languages.push(ManifestLanguage {
            tag: shipped_language.tag.clone(),
            settings: shipped_language.settings.clone(),
            help: shipped_language.help.clone(),
            code: shipped_language.code.clone(),
            order: shipped_language.order,
            default: shipped_language.default,
            baseline: shipped_language.baseline,
            pack: shipped_language.pack.clone(),
            page: shipped_language.font.page_name.clone(),
            text: if shipped_language.is_recovered() {
                "recovered".to_owned()
            } else {
                "translated".to_owned()
            },
            source_archive: shipped_language.source_archive().to_owned(),
            reviewed: shipped_language.reviewed(),
            generated: shipped_language.is_generated(),
            bytes: pack.len(),
            sha256: digest(&pack),
            glyphs,
            new_artwork,
        });
        members.insert(shipped_language.pack.clone(), pack);
        members.insert(
            shipped_language.manifest_member(),
            stalker_content::shipped_manifest(&shipped_language).into_bytes(),
        );
    }

    for (name, data) in overrides {
        if !members.contains_key(name) {
            return Err(format!("the tree has no member {name} to replace").into());
        }
        members.insert(name.clone(), data.clone());
    }

    // The PDA maps are rendered from the members assembled above, so they are
    // built after any override — a replaced level maps itself — and before the
    // import check and the fingerprint, which is what ties a save to the maps
    // its content shipped with.
    {
        let assembled = ContentDatabase::import_members(members.clone())
            .map_err(|error| format!("the tree does not import before its maps: {error}"))?;
        members.extend(pda_map_members(&assembled)?);
    }

    // Prove the tree runs the game before writing it: the same import the
    // browser runs, plus the presentation pack the chrome draws from. An
    // allowlist that drops something the engine needs fails here.
    let content = ContentDatabase::import_members(members.clone())
        .map_err(|error| format!("the tree does not import: {error}"))?;
    let mut chrome = stalker_present::pack::ChromePack::from_content(&content)
        .map_err(|error| format!("the tree has no complete chrome pack: {error}"))?;
    // The languages the runtime discovers must be exactly the ones the
    // authored tree declares, and every one of them has to load out of the
    // finished tree. A pack that ships but does not load is exactly the
    // failure a member list cannot see.
    if content.languages().tags() != languages.tags() {
        return Err(format!(
            "the tree offers {:?} but the authored languages are {:?}",
            content.languages().tags(),
            languages.tags()
        )
        .into());
    }
    for language in languages.iter() {
        chrome
            .set_locale_from_content(&content, &language.tag)
            .map_err(|error| format!("the {} pack does not load: {error}", language.tag))?;
    }

    let dropped = source
        .keys()
        .filter(|name| !is_runtime_member(name))
        .cloned()
        .collect();
    let manifest_members: Vec<ManifestMember> = members
        .iter()
        .map(|(path, data)| ManifestMember {
            path: path.clone(),
            bytes: data.len(),
            sha256: digest(data),
            boot: is_boot_member(path),
        })
        .collect();
    let content_bytes = manifest_members.iter().map(|m| m.bytes as u64).sum();
    Ok(PlayTree {
        manifest: PlayManifest {
            content: CONTENT_DIR.to_owned(),
            content_sha256: content.fingerprint().to_string(),
            content_bytes,
            source_archive: baseline,
            new_game_level: stalker_engine::locations::new_game_level()
                .as_str()
                .to_owned(),
            members: manifest_members,
            languages: manifest_languages,
            pages: members
                .keys()
                .filter_map(|member| stalker_content::page_member_name(member))
                .map(str::to_owned)
                .collect(),
        },
        members,
        dropped,
    })
}

/// A carried pack must parse, hold the whole 395-slot table, and agree with
/// the reading table the runtime will read it through.
fn check_recovered_pack(language: &Language, pack: &[u8]) -> Result<()> {
    let parsed = stalker_formats::data_pack::parse(pack)
        .map_err(|error| format!("{}: {error}", language.tag))?;
    if parsed.text.entry_count() != stalker_content::N70_TEXT_SLOT_COUNT {
        return Err(format!(
            "{} has {} text slots, not {}",
            language.tag,
            parsed.text.entry_count(),
            stalker_content::N70_TEXT_SLOT_COUNT
        )
        .into());
    }
    for slot in 0..parsed.text.entry_count() {
        for &glyph in parsed.text.entry(slot).unwrap() {
            if matches!(
                glyph,
                stalker_formats::text::NEWLINE_GLYPH | stalker_formats::text::SPACE_GLYPH
            ) {
                continue;
            }
            if language.font.page.character(glyph).is_none() {
                return Err(format!(
                    "{} slot {slot} uses glyph {glyph}, which the {} table cannot read",
                    language.tag, language.font.page_name
                )
                .into());
            }
        }
    }
    Ok(())
}

/// Writes the tree to disk: the members under [`CONTENT_DIR`], the manifest
/// beside it.
pub fn write_tree(tree: &PlayTree, output: &Path) -> Result<()> {
    let root = output.join(CONTENT_DIR);
    if root.exists() {
        std::fs::remove_dir_all(&root)?;
    }
    for (name, data) in &tree.members {
        let path = root.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, data)?;
    }
    let mut json = serde_json::to_string_pretty(&tree.manifest)?;
    json.push('\n');
    std::fs::create_dir_all(output)?;
    std::fs::write(output.join(MANIFEST_FILE), json)?;
    // Beside the manifest rather than inside `content/`: the site's tab
    // picture is presentation, and a file in the member directory would be a
    // member the engine never asks for and the fingerprint never covered.
    if let Some(icon) = tree.members.get(ICON_MEMBER) {
        std::fs::write(output.join(FAVICON_FILE), square_icon(icon)?)?;
    }
    Ok(())
}

/// The levels the PDA map covers.
///
/// The underground mazes are the reason it exists — `l4`, `l5`, `l7`, `l9`,
/// `l10`, `l14` and `l15`, where one corridor looks like the next. Every other
/// location is mapped too, not because it is needed to navigate but because a
/// device that shows nothing is indistinguishable from a broken one: a player
/// who opens the PDA above ground should see where they are and decide the map
/// is not useful *here*, rather than wonder whether it works at all.
pub const PDA_MAP_LEVELS: [&str; 17] = [
    "l0", "l1", "l2", "l3", "l4", "l5", "l6", "l7", "l8", "l9", "l10", "l11", "l12", "l13", "l14",
    "l15", "l16",
];

/// The size the PDA map is rendered at.
///
/// Three windows across and over three down — the opening inside the content
/// frame is 156x161 — so a maze has detail worth panning across rather than a
/// postage stamp of the whole level. The runtime still scales nothing: it
/// shows one window of these pixels and moves the window.
pub const PDA_MAP_WIDTH: u32 = 500;
pub const PDA_MAP_HEIGHT: u32 = 480;

/// How far the map camera stands, in bounding-sphere radii.
///
/// Far enough that the level's own bounding sphere fits the frame: the
/// snapshot camera is a 50-degree vertical perspective, so a sphere of radius
/// r is contained from `r / sin(25°)` = 2.37 radii out. The first map was
/// framed at 1.5 to fill a single screen, which cut the edges off every level
/// — acceptable when the map could not move, and pointless now that it pans.
/// The picture grew with the distance so a room keeps the same detail.
pub const PDA_MAP_DISTANCE_IN_RADII: f32 = 2.4;

/// How far above the level the map camera looks down from, in radians. The
/// museum's overview sits at 0.35 — a shallow three-quarter view that reads
/// well for one object and stacks rooms on top of each other for a whole
/// maze. Steeper keeps the recognisable angle while letting corridors show
/// their shape.
pub const PDA_MAP_PITCH_RADIANS: f32 = 0.55;

/// The member carrying each mapped level's camera, so the player dot can be
/// put on the picture at runtime.
pub const PDA_MAP_MANIFEST: &str = "pda-maps.json";

/// Whether a member is one of the generated PDA map assets.
///
/// They are the one thing in the tree the recovered archives did not supply:
/// two images per mapped level plus the camera that made them, rendered here
/// from the members that *are* recovered. Named apart from every archive
/// member so nothing can mistake them for shipped game data.
pub fn is_pda_map_member(name: &str) -> bool {
    name == PDA_MAP_MANIFEST
        || PDA_MAP_LEVELS.iter().any(|level| {
            name == format!("pda-map-{level}.png") || name == format!("pda-rooms-{level}.png")
        })
}

/// One rendered level map: the picture, the room each pixel belongs to, and
/// the camera both were made with.
#[derive(serde::Serialize)]
struct PdaMap {
    width: u32,
    height: u32,
    /// Column-major, as [`stalker_render::Snapshot::project`] consumes it.
    view_projection: [f32; 16],
}

/// Renders the PDA map of every underground level.
///
/// Angled exactly like the museum's overview rather than top-down: it is the
/// picture a player recognises the place from. Each level ships as two images
/// from one render — the colour picture, and a room-index map the runtime
/// masks it with so only rooms the player has stood in are drawn — plus the
/// camera that made them.
fn pda_map_members(content: &ContentDatabase) -> Result<BTreeMap<String, Vec<u8>>> {
    use stalker_scene::compose::{assemble_level_scene, LevelModelAsset};
    use std::rc::Rc;

    let mut members = BTreeMap::new();
    let mut manifest: BTreeMap<String, PdaMap> = BTreeMap::new();
    for name in PDA_MAP_LEVELS {
        let level_id = stalker_content::LevelId::new(format!("levels/{name}"))
            .map_err(|error| format!("{name}: {error}"))?;
        let world = stalker_engine::LevelWorld::build(content, &level_id)
            .map_err(|error| format!("{name}: {error}"))?;
        let bundle = stalker_present::level::world_render_bundle_for_campaign(
            &world,
            content,
            stalker_scene::LevelRuntimeProfile::M3g,
            &stalker_engine::DialogueContext::default(),
        )
        .map_err(|error| format!("{name}: {error}"))?;

        let member_texture = |texture: &str| -> Option<stalker_render::Texture> {
            content
                .asset(texture)
                .and_then(|asset| stalker_render::Texture::decode_catalog(asset.bytes()).ok())
        };
        let mut assets: HashMap<(String, String), LevelModelAsset<stalker_render::Texture>> =
            HashMap::new();
        for asset in &bundle.assets {
            let key = (
                asset.model.clone(),
                asset.texture.clone().unwrap_or_default(),
            );
            if assets.contains_key(&key) {
                continue;
            }
            let Some(bytes) = content.asset(&asset.model).map(|member| member.bytes()) else {
                continue;
            };
            let scene = match asset.format.as_str() {
                "z1" => stalker_scene::from_z1(bytes),
                "m3g" => stalker_scene::from_m3g(bytes),
                // The M3G profile places no Mascot character, and a map has no
                // use for one: it is the rooms that are worth drawing.
                _ => continue,
            };
            let Ok(scene) = scene else { continue };
            assets.insert(
                key,
                LevelModelAsset {
                    scene: Rc::new(scene),
                    texture_override_image: asset.texture.as_deref().and_then(member_texture),
                    material_texture_images: asset
                        .material_textures
                        .iter()
                        .map(|texture| texture.as_deref().and_then(member_texture))
                        .collect(),
                },
            );
        }
        let sprite_textures: HashMap<String, stalker_render::Texture> = bundle
            .sprite_textures
            .iter()
            .filter_map(|texture| Some((texture.clone(), member_texture(texture)?)))
            .collect();

        let mut assembled = assemble_level_scene(&bundle.manifest, &assets, &sprite_textures)
            .map_err(|error| format!("{name}: {error}"))?;
        // Sky boxes enclose their own room, so in a whole-level view every one
        // of them would wrap its neighbours and the map would be a stack of
        // crates. Emptied rather than removed: the partition slots the render
        // gates on are positional.
        for (primitive, is_sky) in assembled
            .scene
            .primitives
            .iter_mut()
            .zip(&assembled.sky_primitives)
        {
            if *is_sky {
                primitive.vertices.clear();
                primitive.indices.clear();
            }
        }
        assembled.scene.bounds = stalker_scene::primitive_bounds(
            &assembled.scene.primitives,
            assembled.scene.skeleton.as_ref(),
        )
        .map_err(|error| format!("{name}: {error}"))?;

        let mut options = stalker_render::SnapshotOptions::museum_preview();
        options.width = PDA_MAP_WIDTH;
        options.height = PDA_MAP_HEIGHT;
        // The whole level, edge to edge: see [`PDA_MAP_DISTANCE_IN_RADII`].
        // The bounds this is measured against are the rooms' own — the sky
        // boxes were emptied above before they were recomputed.
        options.distance_in_radii = PDA_MAP_DISTANCE_IN_RADII;
        options.pitch_radians = PDA_MAP_PITCH_RADIANS;
        let snapshot = stalker_render::render_level(
            &assembled.scene,
            &assembled.texture_images,
            options,
            Some(stalker_render::LevelFrame {
                partitions: &assembled.partitions,
                sky_primitives: &assembled.sky_primitives,
                sky_visible: false,
                force_outside_inspection_light: true,
                build_slot: 0,
            }),
        )
        .map_err(|error| format!("{name}: {error}"))?;

        members.insert(
            format!("pda-map-{name}.png"),
            snapshot
                .png_bytes()
                .map_err(|error| format!("{name}: {error}"))?,
        );
        members.insert(
            format!("pda-rooms-{name}.png"),
            room_index_png(&snapshot).map_err(|error| format!("{name}: {error}"))?,
        );
        manifest.insert(
            name.to_owned(),
            PdaMap {
                width: snapshot.width,
                height: snapshot.height,
                view_projection: snapshot.view_projection,
            },
        );
    }
    let mut json = serde_json::to_vec_pretty(&manifest)?;
    json.push(b'\n');
    members.insert(PDA_MAP_MANIFEST.to_owned(), json);
    Ok(members)
}

/// The room each pixel belongs to, as a grey level: an eight-bit image because
/// no recovered location has more than fifteen rooms, with 255 for the pixels
/// no room owns.
fn room_index_png(snapshot: &stalker_render::Snapshot) -> Result<Vec<u8>> {
    let indices: Vec<u8> = snapshot
        .section_ids
        .iter()
        .map(|slot| u8::try_from(*slot).unwrap_or(u8::MAX))
        .collect();
    let mut output = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut output, snapshot.width, snapshot.height);
        encoder.set_color(png::ColorType::Grayscale);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header()?.write_image_data(&indices)?;
    }
    Ok(output)
}

/// The recovered MIDlet icon, the one `MIDlet-1` names.
pub const ICON_MEMBER: &str = "icon.png";
/// The squared copy of it, written beside the manifest.
pub const FAVICON_FILE: &str = "favicon.png";

/// The MIDlet icon padded to a square.
///
/// It is 36x28 — the shape a 2007 handset menu wanted — and a browser draws a
/// favicon in a square box, so shipping it as it stands stretches the game's
/// own icon. Padding rather than resampling keeps every recovered pixel
/// exactly where it is; transparent margin is the only thing added.
fn square_icon(icon: &[u8]) -> Result<Vec<u8>> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(icon));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info()?;
    let mut source = vec![0; reader.output_buffer_size().ok_or("icon is too large")?];
    let frame = reader.next_frame(&mut source)?;
    let (width, height) = (frame.width, frame.height);
    let channels = match reader.output_color_type() {
        (png::ColorType::Rgba, png::BitDepth::Eight) => 4,
        (png::ColorType::Rgb, png::BitDepth::Eight) => 3,
        (color, depth) => return Err(format!("icon is {color:?}/{depth:?}").into()),
    };
    let side = width.max(height);
    let (left, top) = ((side - width) / 2, (side - height) / 2);
    let mut square = vec![0u8; (side * side * 4) as usize];
    for y in 0..height {
        for x in 0..width {
            let from = ((y * width + x) * channels) as usize;
            let into = (((y + top) * side + x + left) * 4) as usize;
            square[into..into + 3].copy_from_slice(&source[from..from + 3]);
            square[into + 3] = if channels == 4 { source[from + 3] } else { 255 };
        }
    }
    let mut output = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut output, side, side);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header()?.write_image_data(&square)?;
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The allowlist admits the game's data and refuses the 2007 program.
    #[test]
    fn the_allowlist_takes_game_data_and_leaves_the_original_program() {
        for name in [
            "d",
            "g2d",
            "objects",
            "l0",
            "l16",
            "pers.m3g",
            "Barrel1_00.z1",
            "i0.png",
            "t1.bmp",
            "Fire1_00.mbac",
            "a1.mtra",
        ] {
            assert!(is_runtime_member(name), "{name} must ship");
        }
        for name in [
            "Main.class",
            "ah.class",
            "META-INF/MANIFEST.MF",
            "readme.txt",
            "levels.json",
            "placements.bin",
            "0.mid",
            "1.amr",
            "sound.mmf",
        ] {
            assert!(!is_runtime_member(name), "{name} must not ship");
        }
        // `l` alone is not a level and neither is a lowercase-l model name.
        assert!(!is_runtime_member("l"));
        assert!(!is_runtime_member("lamp"));
    }

    #[test]
    fn boot_priority_contains_the_chrome_pack_and_audio() {
        for name in [
            "d",
            "g2d",
            "i0.png",
            "i12.png",
            "fr_game.png",
            "lock.png",
            "dmgL.png",
            "wm.png",
            "antirad.png",
            "languages/en/d",
            "languages/en/language.toml",
            "pages/english/page",
            "ported/audio/menu-n70.ogg",
            "ported/audio/menu-sony-ericsson.ogg",
            "ported/audio/menu-easter-egg.ogg",
            "ported/audio/rifle-fire.ogg",
            "ported/audio/zone-buzz.ogg",
            "ported/audio/geiger-click.ogg",
        ] {
            assert!(
                is_boot_member(name),
                "{name} is needed before background levels finish"
            );
        }
        assert!(
            !is_boot_member("ported/audio/death-music.ogg"),
            "the seven-minute ending track follows the background content"
        );
        for name in ["l0", "l16", "objects", "pers.m3g", "texobj1.png"] {
            assert!(!is_boot_member(name), "{name} may load behind the menu");
        }
    }
}
