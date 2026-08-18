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

use std::collections::BTreeMap;
use std::io::{Cursor, Read};
use std::path::Path;

use sha2::{Digest, Sha256};
use stalker_content::{
    AuthoredLanguages, CodePages, ContentDatabase, FontDonors, Language, LanguageSet,
};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Every member class the engine reads to run the game.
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

/// Builds the play tree from a named authored language tree.
///
/// The tree is a parameter rather than a constant so a gate can hand it a
/// directory with a language added or removed and watch the offer follow,
/// which is the whole claim this design makes.
pub fn build_tree_from(originals: &Path, authored: &AuthoredLanguages) -> Result<PlayTree> {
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
    Ok(())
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
