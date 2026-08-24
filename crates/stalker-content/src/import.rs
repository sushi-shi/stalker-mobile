use crate::languages::LanguageSet;
use crate::{
    compile_dialogue, Diagnostic, DialogueGraph, DialogueId, LevelId, LocalizationRegistry,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use slotmap::{new_key_type, SlotMap};
use std::{
    collections::BTreeMap,
    fmt,
    io::{Cursor, Read},
    sync::Arc,
};

new_key_type! {
    struct AssetKey;
    struct DialogueKey;
    struct LevelKey;
}

const MAX_JAR_BYTES: usize = 32 * 1024 * 1024;
const MAX_JAR_ENTRIES: usize = 4_096;
const MAX_ENTRY_BYTES: u64 = 16 * 1024 * 1024;
const MAX_EXPANDED_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ContentFingerprint(pub [u8; 32]);

impl fmt::Display for ContentFingerprint {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in self.0 {
            write!(formatter, "{byte:02x}")?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentProfile {
    FaithfulN70,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetKind {
    Level,
    ObjectRegistry,
    DataPack,
    ModelM3g,
    ModelZ1,
    TexturePng,
    Audio,
    Class,
    Other,
}

#[derive(Debug, Clone)]
pub struct AssetRecord {
    pub name: String,
    pub kind: AssetKind,
    bytes: Arc<[u8]>,
}

impl AssetRecord {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

#[derive(Debug, Clone)]
pub struct ImportedLevel {
    pub id: LevelId,
    pub source_name: String,
    pub map: Arc<stalker_scene::LevelMap>,
}

#[derive(Debug, Clone)]
pub struct ContentDatabase {
    fingerprint: ContentFingerprint,
    profile: ContentProfile,
    assets: SlotMap<AssetKey, AssetRecord>,
    asset_by_name: BTreeMap<String, AssetKey>,
    dialogues: SlotMap<DialogueKey, Arc<DialogueGraph>>,
    dialogue_by_id: BTreeMap<DialogueId, DialogueKey>,
    levels: SlotMap<LevelKey, ImportedLevel>,
    level_by_id: BTreeMap<LevelId, LevelKey>,
    legacy_text_count: usize,
    languages: LanguageSet,
    definitions: crate::DefinitionSet,
}

impl ContentDatabase {
    /// Imports a complete game archive directly from memory.
    ///
    /// The zip front end alone: it unpacks an archive into the member map
    /// [`Self::import_members`] consumes, which is where every rule about
    /// what content *is* lives. A tree of loose files and a zip of the same
    /// files therefore import identically, fingerprint included. Tests use
    /// this to compose archive evidence with authored members.
    pub fn jar_members(bytes: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, ImportError> {
        if bytes.len() > MAX_JAR_BYTES {
            return Err(ImportError::one(
                "jar.size-limit",
                format!("JAR is {} bytes; limit is {MAX_JAR_BYTES}", bytes.len()),
            ));
        }
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|error| {
            ImportError::one("jar.invalid", format!("cannot read JAR: {error}"))
        })?;
        if archive.len() > MAX_JAR_ENTRIES {
            return Err(ImportError::one(
                "jar.entry-limit",
                format!(
                    "JAR has {} entries; limit is {MAX_JAR_ENTRIES}",
                    archive.len()
                ),
            ));
        }
        let mut files = BTreeMap::<String, Vec<u8>>::new();
        let mut diagnostics = Vec::new();
        let mut expanded_bytes = 0u64;
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).map_err(|error| {
                ImportError::one(
                    "jar.entry",
                    format!("cannot read JAR entry {index}: {error}"),
                )
            })?;
            if entry.is_dir() {
                continue;
            }
            if entry.size() > MAX_ENTRY_BYTES {
                return Err(ImportError::one(
                    "jar.entry-size-limit",
                    format!(
                        "JAR entry {} is {} bytes; limit is {MAX_ENTRY_BYTES}",
                        entry.name(),
                        entry.size()
                    ),
                ));
            }
            expanded_bytes = expanded_bytes.saturating_add(entry.size());
            if expanded_bytes > MAX_EXPANDED_BYTES {
                return Err(ImportError::one(
                    "jar.expanded-size-limit",
                    format!("expanded JAR exceeds {MAX_EXPANDED_BYTES} bytes"),
                ));
            }
            let name = entry.name().trim_start_matches('/').to_owned();
            if !safe_archive_name(&name) {
                diagnostics.push(Diagnostic::new(
                    "jar.unsafe-entry",
                    format!("JAR entry {name:?} is not a safe relative archive path"),
                ));
                continue;
            }
            let mut data = Vec::with_capacity(entry.size() as usize);
            entry.read_to_end(&mut data).map_err(|error| {
                ImportError::one(
                    "jar.entry-read",
                    format!("cannot read JAR entry {name}: {error}"),
                )
            })?;
            if files.insert(name.clone(), data).is_some() {
                diagnostics.push(Diagnostic::new(
                    "jar.duplicate-entry",
                    format!("JAR contains duplicate entry {name}"),
                ));
            }
        }
        if !diagnostics.is_empty() {
            return Err(ImportError { diagnostics });
        }
        Ok(files)
    }

    /// Imports a complete game archive directly from memory.
    pub fn import_jar(bytes: &[u8]) -> Result<Self, ImportError> {
        Self::import_members(Self::jar_members(bytes)?)
    }

    /// Imports a complete game from its members, whatever carried them.
    ///
    /// The fingerprint is over the members rather than over a container, so
    /// the same content identifies itself the same way whether it arrived as
    /// an archive or as a directory tree the page fetched file by file — a
    /// save made under one still fits the other.
    pub fn import_members(files: BTreeMap<String, Vec<u8>>) -> Result<Self, ImportError> {
        let mut diagnostics = Vec::new();
        let mut expanded_bytes = 0u64;
        for (name, data) in &files {
            if !safe_archive_name(name) {
                return Err(ImportError::one(
                    "content.unsafe-member",
                    format!("member {name:?} is not a safe relative path"),
                ));
            }
            if data.len() as u64 > MAX_ENTRY_BYTES {
                return Err(ImportError::one(
                    "content.member-size-limit",
                    format!(
                        "member {name} is {} bytes; limit is {MAX_ENTRY_BYTES}",
                        data.len()
                    ),
                ));
            }
            expanded_bytes = expanded_bytes.saturating_add(data.len() as u64);
        }
        if expanded_bytes > MAX_EXPANDED_BYTES {
            return Err(ImportError::one(
                "content.size-limit",
                format!("the content exceeds {MAX_EXPANDED_BYTES} bytes"),
            ));
        }
        let fingerprint = ContentFingerprint(member_digest(&files));
        let files: BTreeMap<String, Arc<[u8]>> = files
            .into_iter()
            .map(|(name, data)| (name, Arc::from(data)))
            .collect();

        let data_pack = files.get("d").ok_or_else(|| {
            ImportError::one("jar.missing-data", "JAR has no bootstrap data pack 'd'")
        })?;
        let parsed_data = stalker_formats::data_pack::parse(data_pack).map_err(|error| {
            ImportError::one("jar.data-pack", format!("cannot parse data pack: {error}"))
        })?;
        let legacy_text_count = parsed_data.text.entry_count();
        if legacy_text_count != crate::N70_TEXT_SLOT_COUNT {
            diagnostics.push(Diagnostic::new(
                "jar.text-count",
                format!(
                    "N70 profile requires {} text slots, archive has {legacy_text_count}",
                    crate::N70_TEXT_SLOT_COUNT
                ),
            ));
        }
        let object_data = files.get("objects").ok_or_else(|| {
            ImportError::one("jar.missing-objects", "JAR has no 'objects' registry")
        })?;

        // The languages this content offers are whatever its tree holds. No
        // list in code decides it, so a tree with a language added offers it
        // and a tree with one removed does not.
        let languages = LanguageSet::discover(files.keys().map(String::as_str), &|name| {
            files.get(name).map(|bytes| bytes.to_vec())
        })
        .map_err(|error| ImportError::one("content.languages", error.to_string()))?;

        // The definitions the game runs on: a tree that carries its own
        // authored `definitions.toml` member is the shipped game; a tree
        // without one — the raw JAR, museum and oracle input — is the
        // recovered game, whose set is embedded in this crate. The member,
        // not a policy flag, is the one discriminator between the two.
        let definitions = match files.get(crate::DEFINITIONS_MEMBER) {
            Some(bytes) => {
                let source = std::str::from_utf8(bytes).map_err(|_| {
                    ImportError::one("content.definitions", "definitions.toml is not UTF-8 text")
                })?;
                crate::DefinitionSet::from_toml(source)
                    .map_err(|error| ImportError::one("content.definitions", error.to_string()))?
            }
            None => crate::DefinitionSet::from_toml(crate::RECOVERED_DEFINITIONS_SOURCE)
                .map_err(|error| ImportError::one("content.definitions", error.to_string()))?,
        };

        for required in ["pers.m3g", "ForestDecors.m3g", "Lights.m3g"] {
            if !files.contains_key(required) {
                diagnostics.push(Diagnostic::new(
                    "jar.profile",
                    format!("N70 profile requires {required}"),
                ));
            }
        }
        if !diagnostics.is_empty() {
            return Err(ImportError { diagnostics });
        }

        let mut assets = SlotMap::with_key();
        let mut asset_by_name = BTreeMap::new();
        for (name, data) in &files {
            let key = assets.insert(AssetRecord {
                name: name.clone(),
                kind: classify(name),
                bytes: Arc::clone(data),
            });
            asset_by_name.insert(name.clone(), key);
        }

        let mut levels = SlotMap::with_key();
        let mut level_by_id = BTreeMap::new();
        for (name, data) in &files {
            if !is_level_name(name) {
                continue;
            }
            let id = LevelId::new(format!("levels/{name}"))
                .expect("normalized JAR level names are stable IDs");
            let map =
                stalker_scene::from_level_with_objects(data, object_data).map_err(|error| {
                    ImportError::one("jar.level", format!("cannot import level {name}: {error}"))
                })?;
            let key = levels.insert(ImportedLevel {
                id: id.clone(),
                source_name: name.clone(),
                map: Arc::new(map),
            });
            level_by_id.insert(id, key);
        }
        if levels.is_empty() {
            return Err(ImportError::one(
                "jar.missing-levels",
                "JAR contains no l0-l99 level resources",
            ));
        }

        let mut database = Self {
            fingerprint,
            profile: ContentProfile::FaithfulN70,
            assets,
            asset_by_name,
            dialogues: SlotMap::with_key(),
            dialogue_by_id: BTreeMap::new(),
            levels,
            level_by_id,
            legacy_text_count,
            languages,
            definitions,
        };
        // The recovered conversation graphs are part of the N70 profile, not
        // of the archive bytes; every successful import carries them.
        crate::install_n70_dialogues(&mut database).map_err(|error| {
            ImportError::one(
                "jar.dialogues",
                format!("cannot install dialogues: {error}"),
            )
        })?;
        Ok(database)
    }

    pub fn fingerprint(&self) -> ContentFingerprint {
        self.fingerprint
    }

    pub fn profile(&self) -> ContentProfile {
        self.profile
    }

    pub fn legacy_text_count(&self) -> usize {
        self.legacy_text_count
    }

    /// Every language this content offers, in the order the selector cycles
    /// them.
    pub fn languages(&self) -> &LanguageSet {
        &self.languages
    }

    /// The authored data set this content runs on: the tree's own
    /// `definitions.toml` member, or the embedded recovered set when the
    /// content (a raw JAR) carries none.
    pub fn definitions(&self) -> &crate::DefinitionSet {
        &self.definitions
    }

    /// Every member name, in order.
    pub fn asset_names(&self) -> impl Iterator<Item = &str> {
        self.asset_by_name.keys().map(String::as_str)
    }

    pub fn asset(&self, name: &str) -> Option<&AssetRecord> {
        self.asset_by_name
            .get(name)
            .and_then(|key| self.assets.get(*key))
    }

    pub fn level(&self, id: &LevelId) -> Option<&ImportedLevel> {
        self.level_by_id
            .get(id)
            .and_then(|key| self.levels.get(*key))
    }

    pub fn level_ids(&self) -> impl Iterator<Item = &LevelId> {
        self.level_by_id.keys()
    }

    pub fn install_dialogue_source(
        &mut self,
        source: &str,
        localization: Option<&LocalizationRegistry>,
    ) -> Result<DialogueId, ContentError> {
        let graph = compile_dialogue(source, localization)
            .map_err(|error| ContentError::Dialogue(error.to_string()))?;
        let id = graph.id.clone();
        if self.dialogue_by_id.contains_key(&id) {
            return Err(ContentError::DuplicateDialogue(id));
        }
        let key = self.dialogues.insert(Arc::new(graph));
        self.dialogue_by_id.insert(id.clone(), key);
        Ok(id)
    }

    pub fn dialogue(&self, id: &DialogueId) -> Option<&Arc<DialogueGraph>> {
        self.dialogue_by_id
            .get(id)
            .and_then(|key| self.dialogues.get(*key))
    }

    pub fn dialogue_ids(&self) -> impl Iterator<Item = &DialogueId> {
        self.dialogue_by_id.keys()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContentError {
    Dialogue(String),
    DuplicateDialogue(DialogueId),
}

impl fmt::Display for ContentError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Dialogue(message) => formatter.write_str(message),
            Self::DuplicateDialogue(id) => write!(formatter, "dialogue {id} is already installed"),
        }
    }
}

impl std::error::Error for ContentError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportError {
    pub diagnostics: Vec<Diagnostic>,
}

impl ImportError {
    fn one(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            diagnostics: vec![Diagnostic::new(code, message)],
        }
    }
}

impl fmt::Display for ImportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, diagnostic) in self.diagnostics.iter().enumerate() {
            if index != 0 {
                formatter.write_str("; ")?;
            }
            diagnostic.fmt(formatter)?;
        }
        Ok(())
    }
}

impl std::error::Error for ImportError {}

/// The fingerprint of a member set: every name and every byte, in name order,
/// length-prefixed so no two different sets can hash alike.
fn member_digest(files: &BTreeMap<String, Vec<u8>>) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update((files.len() as u64).to_le_bytes());
    for (name, data) in files {
        hasher.update((name.len() as u64).to_le_bytes());
        hasher.update(name.as_bytes());
        hasher.update((data.len() as u64).to_le_bytes());
        hasher.update(data);
    }
    hasher.finalize().into()
}

fn is_level_name(name: &str) -> bool {
    name.strip_prefix('l').is_some_and(|suffix| {
        !suffix.is_empty() && suffix.bytes().all(|byte| byte.is_ascii_digit())
    })
}

fn safe_archive_name(name: &str) -> bool {
    !name.is_empty()
        && !name.contains(['\\', '\0'])
        && name
            .split('/')
            .all(|component| !component.is_empty() && component != "." && component != "..")
}

fn classify(name: &str) -> AssetKind {
    if is_level_name(name) {
        AssetKind::Level
    } else if name == "objects" {
        AssetKind::ObjectRegistry
    } else if name == "d" {
        AssetKind::DataPack
    } else if name.ends_with(".m3g") {
        AssetKind::ModelM3g
    } else if name.ends_with(".z1") {
        AssetKind::ModelZ1
    } else if name.ends_with(".png") {
        AssetKind::TexturePng
    } else if name.ends_with(".amr") || name.ends_with(".mid") || name.ends_with(".mmf") {
        AssetKind::Audio
    } else if name.ends_with(".class") {
        AssetKind::Class
    } else {
        AssetKind::Other
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn rejects_a_jar_without_required_content() {
        let cursor = Cursor::new(Vec::new());
        let mut writer = zip::ZipWriter::new(cursor);
        writer
            .start_file("readme", zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"not a game").unwrap();
        let bytes = writer.finish().unwrap().into_inner();
        let error = ContentDatabase::import_jar(&bytes).unwrap_err();
        assert!(error.to_string().contains("bootstrap data pack"));
    }

    #[test]
    fn the_fingerprint_follows_the_members_not_the_container() {
        let members = |body: &[u8]| {
            BTreeMap::from([("d".to_owned(), body.to_vec()), ("g2d".to_owned(), vec![1])])
        };
        assert_eq!(
            member_digest(&members(b"abc")),
            member_digest(&members(b"abc"))
        );
        assert_ne!(
            member_digest(&members(b"abc")),
            member_digest(&members(b"acb"))
        );
        // A name moving between members has to change it too, or two
        // different trees would claim to be the same content.
        let moved = BTreeMap::from([
            ("d".to_owned(), vec![1]),
            ("g2d".to_owned(), b"abc".to_vec()),
        ]);
        assert_ne!(member_digest(&members(b"abc")), member_digest(&moved));
    }
}
