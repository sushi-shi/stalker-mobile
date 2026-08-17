//! Builds the deployable play-content bundle.
//!
//! The website's `/play/` page runs the recovered game, so the content has to
//! ship with the site rather than being uploaded by the visitor. That makes
//! the bundle a *third* packaging profile beside the encyclopedia's `full`
//! and `safe`, with its own rule about what may go in:
//!
//! > The play profile carries exactly the archive members the engine reads to
//! > run the game, and nothing else.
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
//! Beside the game data the bundle carries the recovered text of the other two
//! surviving languages, as their build's `d` pack verbatim
//! (`java/reconstruction/content/localization.toml` is the provenance record).
//! Russian needs no copy: it is the archive the bundle is built from, so the
//! root `d` is already its pack.
//!
//! It also carries a `d` pack for each language the original never shipped.
//! Those are *generated here, at build time*, out of `_originals`: the
//! recovered atlas has no cell for the letters Belarusian, Ukrainian and
//! Polish need, so `stalker_content::generate_font_pack` cuts a whole new font
//! resource per language from recovered pixels and encodes that language's
//! catalog against it. The faces contain recovered pixels, which is exactly
//! why they are built rather than committed.

use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};
use std::path::Path;

use sha2::{Digest, Sha256};
use stalker_content::{ContentDatabase, FontDonors, FONT_LOCALES, RECOVERED_LOCALES};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Every archive member class the engine reads to run the game.
///
/// `d` is the bootstrap data pack (fonts, text, sprite and composite tables),
/// `g2d` the packed HUD image stream, `objects` the level object registry,
/// `l<n>` the seventeen levels, and the rest the models, textures and audio
/// the levels and chrome name. Anything else in the archive is not loaded by
/// any code path in `stalker-content`, `stalker-scene` or `stalker-present`.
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
    MemberRule::Suffix(".amr"),
    MemberRule::Suffix(".mid"),
    MemberRule::Suffix(".mmf"),
];

enum MemberRule {
    Exact(&'static str),
    Suffix(&'static str),
    /// `l0` .. `l99`: the recovered level resources.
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

/// The archive the bundle is built from. Russian N70 is the canonical
/// baseline, and [`RECOVERED_LOCALES`] pins Russian to the root `d`, so this
/// is not a default but a requirement the run asserts.
pub const BASELINE_ARCHIVE: &str = "nokia-n70_ru.jar";

/// The name the page fetches the bundle under.
pub const BUNDLE_FILE: &str = "stalker-n70.zip";

#[derive(serde::Serialize)]
pub struct BundleManifest {
    /// The bundle file the page fetches, relative to the manifest.
    pub bundle: String,
    pub bundle_bytes: u64,
    pub bundle_sha256: String,
    /// The archive every game member came from.
    pub source_archive: String,
    /// The level a fresh campaign opens, in the recovered new-game flow.
    pub new_game_level: String,
    pub members: usize,
    pub locales: Vec<ManifestLocale>,
    /// The languages whose font resource is generated rather than recovered.
    pub fonts: Vec<ManifestFont>,
}

#[derive(serde::Serialize)]
pub struct ManifestLocale {
    pub tag: String,
    pub data_pack: String,
    pub source_archive: String,
    pub bytes: usize,
    pub sha256: String,
}

/// One generated font resource, with the shape that makes it reviewable: how
/// many cells the face has and how many of them are new artwork rather than
/// recovered pixels.
#[derive(serde::Serialize)]
pub struct ManifestFont {
    pub tag: String,
    pub data_pack: String,
    /// The recovered archive the face's cells were cut from.
    pub source_archive: String,
    pub bytes: usize,
    pub sha256: String,
    pub glyphs: usize,
    pub new_artwork: usize,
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

pub fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The finished bundle: the zip the page fetches and the manifest beside it.
pub struct PlayBundle {
    pub bytes: Vec<u8>,
    pub manifest: BundleManifest,
    /// Members of the source archive the allowlist left behind.
    pub dropped: Vec<String>,
}

/// Builds the play bundle from the recovered archives in `originals`.
///
/// Every check the deployable content has to pass runs here rather than in
/// the CLI, so the gate beside this crate exercises the same path the site
/// build does.
pub fn build_bundle(originals: &Path) -> Result<PlayBundle> {
    let source = read_archive(originals, BASELINE_ARCHIVE)?;
    let mut bundle_members: BTreeMap<String, Vec<u8>> = source
        .iter()
        .filter(|(name, _)| is_runtime_member(name))
        .map(|(name, data)| (name.clone(), data.clone()))
        .collect();
    if bundle_members.is_empty() {
        return Err(format!("{BASELINE_ARCHIVE} holds no runtime members").into());
    }

    // The recovered locale packs. Russian must already be the root `d`: the
    // bundle is the Russian archive, and the sprite tables the chrome draws
    // come from that same pack.
    let mut manifest_locales = Vec::new();
    let mut donor_data_packs: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for locale in RECOVERED_LOCALES {
        let pack = if locale.data_pack == "d" {
            if locale.source_archive != BASELINE_ARCHIVE {
                return Err(format!(
                    "{} claims the root data pack but comes from {}",
                    locale.tag, locale.source_archive
                )
                .into());
            }
            source
                .get("d")
                .ok_or_else(|| format!("{BASELINE_ARCHIVE} has no `d`"))?
                .clone()
        } else {
            let other = read_archive(originals, locale.source_archive)?;
            let pack = other
                .get("d")
                .ok_or_else(|| format!("{} has no `d`", locale.source_archive))?
                .clone();
            bundle_members.insert(locale.data_pack.to_owned(), pack.clone());
            pack
        };
        // Every shipped pack must parse, hold the whole 395-slot table, and
        // agree with the code page the runtime will read it through.
        let parsed = stalker_formats::data_pack::parse(&pack)
            .map_err(|error| format!("{}: {error}", locale.source_archive))?;
        if parsed.text.entry_count() != stalker_content::N70_TEXT_SLOT_COUNT {
            return Err(format!(
                "{} has {} text slots, not {}",
                locale.tag,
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
                if locale.page.character(glyph).is_none() {
                    return Err(format!(
                        "{} slot {slot} uses glyph {glyph}, which {:?} cannot read",
                        locale.tag, locale.page
                    )
                    .into());
                }
            }
        }
        manifest_locales.push(ManifestLocale {
            tag: locale.tag.to_owned(),
            data_pack: locale.data_pack.to_owned(),
            source_archive: locale.source_archive.to_owned(),
            bytes: pack.len(),
            sha256: digest(&pack),
        });
        donor_data_packs.insert(locale.source_archive.to_owned(), pack);
    }

    // The generated font resources. The recovered atlas has no cell for the
    // letters Belarusian, Ukrainian and Polish need, so each of those gets a
    // whole new face cut from recovered pixels and its catalog encoded against
    // it. Russian, English and Czech get a generated face too, but the bundle
    // keeps carrying their recovered packs: their faces are the control that
    // proves the cutter faithful, and `stalker-present` renders every
    // recovered slot through both to hold it to that.
    let donors = FontDonors::read(&|archive| donor_data_packs.get(archive).cloned())?;
    let mut manifest_fonts = Vec::new();
    for locale in FONT_LOCALES.iter().filter(|locale| locale.generated) {
        let generated = stalker_content::generate_font_pack(locale, &donors)?;
        manifest_fonts.push(ManifestFont {
            tag: locale.tag.to_owned(),
            data_pack: locale.data_pack.to_owned(),
            source_archive: locale.source_archive.to_owned(),
            bytes: generated.bytes.len(),
            sha256: digest(&generated.bytes),
            glyphs: generated.font.glyph_count(),
            new_artwork: generated.font.new_artwork(),
        });
        bundle_members.insert(locale.data_pack.to_owned(), generated.bytes);
    }

    // Write the bundle as a zip so the existing importer reads it unchanged.
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options: zip::write::SimpleFileOptions = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        // A reproducible build needs a fixed timestamp; the zip epoch is the
        // earliest the format can express.
        .last_modified_time(zip::DateTime::default());
    for (name, data) in &bundle_members {
        writer.start_file(name, options)?;
        writer.write_all(data)?;
    }
    let bundle = writer.finish()?.into_inner();

    // Prove the bundle is playable before writing it: the same import the
    // browser runs, plus the presentation pack the chrome draws from. An
    // allowlist that drops something the engine needs fails here.
    let content = ContentDatabase::import_jar(&bundle)
        .map_err(|error| format!("the bundle does not import: {error}"))?;
    let mut chrome = stalker_present::pack::ChromePack::from_content(&content)
        .map_err(|error| format!("the bundle has no complete chrome pack: {error}"))?;
    // Every language the runtime can ask for has to load out of the finished
    // bundle, generated ones included. A pack that ships but does not load is
    // exactly the failure a member list cannot see.
    for locale in FONT_LOCALES {
        if content.asset(locale.data_pack).is_none() {
            return Err(format!("the bundle lost {}", locale.data_pack).into());
        }
        chrome
            .set_locale_from_content(&content, locale.tag)
            .map_err(|error| format!("the bundle's {} pack does not load: {error}", locale.tag))?;
    }

    let dropped = source
        .keys()
        .filter(|name| !is_runtime_member(name))
        .cloned()
        .collect();
    Ok(PlayBundle {
        bytes: bundle,
        manifest: BundleManifest {
            bundle: BUNDLE_FILE.to_owned(),
            bundle_bytes: 0,
            bundle_sha256: String::new(),
            source_archive: BASELINE_ARCHIVE.to_owned(),
            new_game_level: stalker_engine::locations::new_game_level()
                .as_str()
                .to_owned(),
            members: bundle_members.len(),
            locales: manifest_locales,
            fonts: manifest_fonts,
        },
        dropped,
    })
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
            "1.amr",
            "0.mid",
            "sound.mmf",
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
        ] {
            assert!(!is_runtime_member(name), "{name} must not ship");
        }
        // `l` alone is not a level and neither is a lowercase-l model name.
        assert!(!is_runtime_member("l"));
        assert!(!is_runtime_member("lamp"));
    }
}
