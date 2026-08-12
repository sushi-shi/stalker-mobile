//! Classpath resource access, backed by the original JAR.
//!
//! The recovered code reaches every asset through three call shapes that all
//! resolve to a classpath lookup:
//!
//! ```text
//! Application.instance.getClass().getResourceAsStream("/d")
//! Image.createImage("/i0.png")
//! Loader.load("/pers.m3g")
//! ```
//!
//! Reading the user's own JAR directly is both the most faithful model (the
//! paths are exactly the JAR entry names) and the one that needs no asset
//! conversion step and redistributes nothing. The N70 build is 509 KB across
//! 163 entries, so the whole archive is simply held in memory.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;

use stalker_jvm::{DataInputStream, JavaError, JavaResult};

/// A classpath the game can read resources from.
pub trait ResourceSource {
    /// `getResourceAsStream(path)`. Returns `None` where Java returns `null`.
    ///
    /// Paths are given as the recovered code writes them, with a leading slash.
    fn open(&self, path: &str) -> Option<&[u8]>;

    /// Entry names, sorted, without leading slashes. For tooling and tests.
    fn entries(&self) -> Vec<String>;

    /// `MIDlet.getAppProperty(key)`.
    ///
    /// The default covers a bare JAR by reading its manifest. Installed MIDlets
    /// may have a sidecar JAD whose attributes override the manifest; the JAR
    /// implementation below retains that descriptor separately from the
    /// classpath and applies the override here.
    fn application_property(&self, key: &str) -> Option<String> {
        let manifest = self.open("/META-INF/MANIFEST.MF")?;
        parse_application_properties(manifest).remove(key)
    }

    /// Convenience wrapper returning a Java-shaped reader.
    ///
    /// The original dereferences the result of `getResourceAsStream` without a
    /// null check, so a missing resource is a `NullPointerException` there; it
    /// is reported here rather than panicking so callers inside a guarded
    /// region can reproduce the original control flow.
    fn open_stream(&self, path: &str) -> JavaResult<DataInputStream<'_>> {
        self.open(path)
            .map(DataInputStream::new)
            .ok_or(JavaError::NullPointer)
    }
}

fn normalise(path: &str) -> String {
    path.trim_start_matches('/').to_string()
}

/// Parses manifest/JAD `Name: value` attributes, including continuation lines.
fn parse_application_properties(bytes: &[u8]) -> BTreeMap<String, String> {
    let text = String::from_utf8_lossy(bytes);
    let mut properties = BTreeMap::new();
    let mut current_name: Option<String> = None;
    let mut current_value = String::new();

    let flush = |name: &mut Option<String>, value: &mut String, out: &mut BTreeMap<_, _>| {
        if let Some(name) = name.take() {
            out.insert(name, std::mem::take(value));
        }
    };
    for raw_line in text.lines() {
        let line = raw_line.trim_end_matches('\r');
        if let Some(continuation) = line.strip_prefix(' ') {
            if current_name.is_some() {
                current_value.push_str(continuation);
            }
            continue;
        }
        flush(&mut current_name, &mut current_value, &mut properties);
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        current_name = Some(name.trim().to_string());
        current_value.push_str(value.trim());
    }
    flush(&mut current_name, &mut current_value, &mut properties);
    properties
}

/// A `ResourceSource` over an original `.jar`.
#[derive(Debug, Clone)]
pub struct JarResourceSource {
    entries: BTreeMap<String, Vec<u8>>,
    descriptor_properties: BTreeMap<String, String>,
}

impl JarResourceSource {
    /// Reads every entry of the archive into memory.
    pub fn open(archive: &Path) -> JavaResult<Self> {
        let file = std::fs::File::open(archive)
            .map_err(|error| JavaError::Io(format!("{}: {error}", archive.display())))?;
        let mut zip = zip::ZipArchive::new(file)
            .map_err(|error| JavaError::Io(format!("{}: {error}", archive.display())))?;

        let mut entries = BTreeMap::new();
        for index in 0..zip.len() {
            let mut entry = zip
                .by_index(index)
                .map_err(|error| JavaError::Io(format!("entry {index}: {error}")))?;
            if entry.is_dir() {
                continue;
            }
            let name = entry.name().to_string();
            let mut data = Vec::with_capacity(entry.size() as usize);
            entry
                .read_to_end(&mut data)
                .map_err(|error| JavaError::Io(format!("{name}: {error}")))?;
            entries.insert(name, data);
        }
        let descriptor = archive.with_extension("jad");
        let descriptor_properties = match std::fs::read(&descriptor) {
            Ok(bytes) => parse_application_properties(&bytes),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => BTreeMap::new(),
            Err(error) => {
                return Err(JavaError::Io(format!("{}: {error}", descriptor.display())));
            }
        };
        Ok(Self {
            entries,
            descriptor_properties,
        })
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Every entry name, in the archive's sorted order.
    ///
    /// The device had no directory listing -- `getResourceAsStream` takes a
    /// path and nothing enumerates. This exists for corpus tests that need to
    /// sweep every blob of a kind; game code must not use it, because the
    /// original could not have.
    pub fn names(&self) -> Vec<String> {
        self.entries.keys().cloned().collect()
    }
}

impl ResourceSource for JarResourceSource {
    fn open(&self, path: &str) -> Option<&[u8]> {
        self.entries.get(&normalise(path)).map(Vec::as_slice)
    }

    fn entries(&self) -> Vec<String> {
        self.entries.keys().cloned().collect()
    }

    fn application_property(&self, key: &str) -> Option<String> {
        self.descriptor_properties.get(key).cloned().or_else(|| {
            self.open("/META-INF/MANIFEST.MF")
                .and_then(|manifest| parse_application_properties(manifest).remove(key))
        })
    }
}

/// A `ResourceSource` built from explicit bytes, for tests and fixtures.
#[derive(Debug, Clone, Default)]
pub struct MemoryResourceSource {
    entries: BTreeMap<String, Vec<u8>>,
}

impl MemoryResourceSource {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, path: &str, data: Vec<u8>) -> &mut Self {
        self.entries.insert(normalise(path), data);
        self
    }
}

impl ResourceSource for MemoryResourceSource {
    fn open(&self, path: &str) -> Option<&[u8]> {
        self.entries.get(&normalise(path)).map(Vec::as_slice)
    }

    fn entries(&self) -> Vec<String> {
        self.entries.keys().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn leading_slash_is_optional_on_lookup() {
        let mut source = MemoryResourceSource::new();
        source.insert("/d", vec![1, 2, 3]);
        assert_eq!(source.open("/d"), Some(&[1u8, 2, 3][..]));
        assert_eq!(source.open("d"), Some(&[1u8, 2, 3][..]));
        assert_eq!(source.open("/missing"), None);
    }

    #[test]
    fn missing_resource_reports_a_null_pointer() {
        let source = MemoryResourceSource::new();
        assert_eq!(
            source.open_stream("/nope").unwrap_err(),
            JavaError::NullPointer
        );
    }

    #[test]
    fn application_properties_join_continuations() {
        let mut source = MemoryResourceSource::new();
        source.insert(
            "/META-INF/MANIFEST.MF",
            b"Name: first\r\nLong: one\r\n two\r\n\r\n".to_vec(),
        );
        assert_eq!(
            source.application_property("Name").as_deref(),
            Some("first")
        );
        assert_eq!(
            source.application_property("Long").as_deref(),
            Some("onetwo")
        );
        assert_eq!(source.application_property("Missing"), None);
    }

    #[test]
    fn a_sidecar_descriptor_overrides_the_jar_manifest() {
        let directory = std::env::temp_dir().join(format!(
            "stalker-midlet-properties-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let archive = directory.join("game.jar");
        let file = std::fs::File::create(&archive).unwrap();
        let mut jar = zip::ZipWriter::new(file);
        jar.start_file(
            "META-INF/MANIFEST.MF",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        jar.write_all(b"Manifest-Version: 1.0\r\nSiteURL: http://manifest\r\n")
            .unwrap();
        jar.finish().unwrap();
        std::fs::write(
            directory.join("game.jad"),
            b"MIDlet-Name: Test\r\nSiteURL: http://descriptor\r\n",
        )
        .unwrap();

        let source = JarResourceSource::open(&archive).unwrap();
        assert_eq!(
            source.application_property("SiteURL").as_deref(),
            Some("http://descriptor")
        );
        let _ = std::fs::remove_dir_all(directory);
    }

    /// The real N70 archive, when it is present. Skipped elsewhere so the
    /// crate's tests stay runnable without the corpus.
    #[test]
    fn reads_the_original_n70_archive() {
        let archive =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../_originals/Stalker_ru_nokn70.jar");
        if !archive.exists() {
            eprintln!("skipping: {} not present", archive.display());
            return;
        }
        let source = JarResourceSource::open(&archive).expect("open jar");
        assert_eq!(source.len(), 163, "the N70 build has 163 entries");

        // The three call shapes the recovered code actually uses.
        assert!(source.open("/d").is_some(), "the data pack must resolve");
        assert!(source.open("/l0").is_some(), "level 0 must resolve");
        assert!(
            source.open("/pers.m3g").is_some(),
            "the character model must resolve"
        );
        assert!(
            source.open("/i0.png").is_some(),
            "the splash image must resolve"
        );
        assert!(
            source.open("/0.mid").is_some(),
            "the music track must resolve"
        );
        assert_eq!(
            source.application_property("SiteURL").as_deref(),
            Some("http://wap.igraem.net"),
            "the installed MIDlet property comes from the sidecar JAD"
        );

        // `/d` is the bootstrap pack opened by ResourceManager's class
        // initialiser; its size is fixed by the archive.
        assert_eq!(source.open("/d").unwrap().len(), 35314);
    }
}
