//! `javax.microedition.rms.RecordStore` behind a trait.
//!
//! The game keeps three stores: `qpset` (sound, vibration, player count),
//! `qppla` (profile names), and `qpmrsp` (the save). All three are unversioned,
//! fixed-order streams whose array lengths come from the running build, so a
//! decoder has to be build-aware. Storage itself is just named byte records.
//!
//! `ResourceManager.replaceRecordStore` deletes the store and recreates it with
//! a single record, so record IDs restart at 1 each time -- a detail that
//! matters for byte-exact save comparison.

use std::collections::BTreeMap;

use stalker_jvm::{JavaError, JavaResult};

pub trait RecordStorage {
    /// `RecordStore.listRecordStores()`. The handset returns a snapshot array;
    /// callers may therefore delete stores while iterating this result. MIDP
    /// specifies `null`, not an empty array, when no stores exist.
    fn list_stores(&self) -> Option<Vec<String>>;

    /// `RecordStore.openRecordStore(name, createIfNecessary)`.
    fn open(&mut self, name: &str, create_if_necessary: bool) -> JavaResult<()>;

    /// `RecordStore.closeRecordStore()` for one open handle.
    fn close(&mut self, name: &str) -> JavaResult<()>;

    /// `RecordStore.deleteRecordStore(name)`. Errors when absent, as Java does.
    fn delete_store(&mut self, name: &str) -> JavaResult<()>;

    /// `addRecord(data, 0, data.length)`, returning the new record ID.
    fn add_record(&mut self, name: &str, data: &[u8]) -> JavaResult<i32>;

    /// `getRecord(recordId)`. IDs are one-based.
    fn get_record(&self, name: &str, record_id: i32) -> JavaResult<Vec<u8>>;

    /// `getNumRecords()`.
    fn record_count(&self, name: &str) -> JavaResult<i32>;

    /// Whether the store exists at all, so a caller can reproduce the
    /// "no store" path without provoking an exception.
    fn contains(&self, name: &str) -> bool;
}

/// An in-memory `RecordStorage` for tests and the trace harness.
///
/// The native host persists the same structure to disk; keeping the semantics
/// here means both share one implementation of the awkward parts.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MemoryRecordStorage {
    stores: BTreeMap<String, Vec<Vec<u8>>>,
    open_counts: BTreeMap<String, usize>,
}

impl MemoryRecordStorage {
    pub fn new() -> Self {
        Self::default()
    }

    /// Every store and its records, for byte-exact comparison.
    pub fn snapshot(&self) -> &BTreeMap<String, Vec<Vec<u8>>> {
        &self.stores
    }
}

impl RecordStorage for MemoryRecordStorage {
    fn list_stores(&self) -> Option<Vec<String>> {
        (!self.stores.is_empty()).then(|| self.stores.keys().cloned().collect())
    }

    fn open(&mut self, name: &str, create_if_necessary: bool) -> JavaResult<()> {
        if !self.stores.contains_key(name) {
            if !create_if_necessary {
                return Err(JavaError::RecordStore(format!(
                    "RecordStoreNotFoundException: {name}"
                )));
            }
            self.stores.insert(name.to_string(), Vec::new());
        }
        *self.open_counts.entry(name.to_string()).or_default() += 1;
        Ok(())
    }

    fn close(&mut self, name: &str) -> JavaResult<()> {
        let count = self.open_counts.get_mut(name).ok_or_else(|| {
            JavaError::RecordStore(format!("RecordStoreNotOpenException: {name}"))
        })?;
        if *count == 0 {
            return Err(JavaError::RecordStore(format!(
                "RecordStoreNotOpenException: {name}"
            )));
        }
        *count -= 1;
        if *count == 0 {
            self.open_counts.remove(name);
        }
        Ok(())
    }

    fn delete_store(&mut self, name: &str) -> JavaResult<()> {
        if self.open_counts.get(name).copied().unwrap_or(0) != 0 {
            return Err(JavaError::RecordStore(format!(
                "RecordStoreException: store is open: {name}"
            )));
        }
        self.stores
            .remove(name)
            .map(|_| ())
            .ok_or_else(|| JavaError::RecordStore(format!("RecordStoreNotFoundException: {name}")))
    }

    fn add_record(&mut self, name: &str, data: &[u8]) -> JavaResult<i32> {
        let records = self.stores.get_mut(name).ok_or_else(|| {
            JavaError::RecordStore(format!("RecordStoreNotOpenException: {name}"))
        })?;
        records.push(data.to_vec());
        Ok(records.len() as i32)
    }

    fn get_record(&self, name: &str, record_id: i32) -> JavaResult<Vec<u8>> {
        let records = self.stores.get(name).ok_or_else(|| {
            JavaError::RecordStore(format!("RecordStoreNotOpenException: {name}"))
        })?;
        if record_id < 1 || record_id as usize > records.len() {
            return Err(JavaError::RecordStore(format!(
                "InvalidRecordIDException: {record_id}"
            )));
        }
        Ok(records[record_id as usize - 1].clone())
    }

    fn record_count(&self, name: &str) -> JavaResult<i32> {
        self.stores
            .get(name)
            .map(|records| records.len() as i32)
            .ok_or_else(|| JavaError::RecordStore(format!("RecordStoreNotOpenException: {name}")))
    }

    fn contains(&self, name: &str) -> bool {
        self.stores.contains_key(name)
    }
}

/// A `RecordStorage` that persists to a directory, for the native host.
///
/// The device's RMS survived the handset being switched off, so the desktop
/// equivalent has to survive the process exiting. One file per store, holding
/// the records back to back with a four-byte big-endian length prefix each --
/// big-endian because every other length in this game is, and the file is read
/// back by the same `DataInputStream` conventions.
///
/// The in-memory implementation above is the semantic reference; this wraps it
/// so the awkward parts (one-based IDs, delete-then-recreate, the
/// not-found/not-open distinction) have exactly one implementation. Only the
/// load and store steps are new.
#[derive(Debug)]
pub struct FsRecordStorage {
    directory: std::path::PathBuf,
    memory: MemoryRecordStorage,
}

impl FsRecordStorage {
    /// Opens (and creates) a store directory, loading whatever is already there.
    pub fn open_directory(directory: impl Into<std::path::PathBuf>) -> JavaResult<Self> {
        let directory = directory.into();
        std::fs::create_dir_all(&directory)
            .map_err(|error| JavaError::RecordStore(format!("{}: {error}", directory.display())))?;

        let mut memory = MemoryRecordStorage::new();
        let entries = std::fs::read_dir(&directory)
            .map_err(|error| JavaError::RecordStore(format!("{}: {error}", directory.display())))?;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|extension| extension.to_str()) != Some("rms") {
                continue;
            }
            let Some(name) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            memory.stores.insert(name.to_string(), Vec::new());
            for record in decode_records(&bytes) {
                memory
                    .stores
                    .get_mut(name)
                    .expect("store was inserted")
                    .push(record);
            }
        }

        Ok(Self { directory, memory })
    }

    fn path_for(&self, name: &str) -> std::path::PathBuf {
        self.directory.join(format!("{name}.rms"))
    }

    fn flush(&self, name: &str) -> JavaResult<()> {
        let path = self.path_for(name);
        match self.memory.snapshot().get(name) {
            Some(records) => std::fs::write(&path, encode_records(records)),
            None => match std::fs::remove_file(&path) {
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
                other => other,
            },
        }
        .map_err(|error| JavaError::RecordStore(format!("{}: {error}", path.display())))
    }

    /// The in-memory view, for byte-exact comparison against a captured save.
    pub fn snapshot(&self) -> &BTreeMap<String, Vec<Vec<u8>>> {
        self.memory.snapshot()
    }
}

/// Serialises records as length-prefixed byte runs.
fn encode_records(records: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    for record in records {
        out.extend_from_slice(&(record.len() as u32).to_be_bytes());
        out.extend_from_slice(record);
    }
    out
}

/// The inverse. A truncated tail is dropped rather than panicking: a save
/// interrupted mid-write should lose the incomplete record, not the store.
fn decode_records(bytes: &[u8]) -> Vec<Vec<u8>> {
    let mut records = Vec::new();
    let mut cursor = 0usize;
    while cursor + 4 <= bytes.len() {
        let length = u32::from_be_bytes([
            bytes[cursor],
            bytes[cursor + 1],
            bytes[cursor + 2],
            bytes[cursor + 3],
        ]) as usize;
        cursor += 4;
        if cursor + length > bytes.len() {
            break;
        }
        records.push(bytes[cursor..cursor + length].to_vec());
        cursor += length;
    }
    records
}

impl RecordStorage for FsRecordStorage {
    fn list_stores(&self) -> Option<Vec<String>> {
        self.memory.list_stores()
    }

    fn open(&mut self, name: &str, create_if_necessary: bool) -> JavaResult<()> {
        let existed = self.memory.contains(name);
        self.memory.open(name, create_if_necessary)?;
        if !existed {
            self.flush(name)?;
        }
        Ok(())
    }

    fn close(&mut self, name: &str) -> JavaResult<()> {
        self.memory.close(name)
    }

    fn delete_store(&mut self, name: &str) -> JavaResult<()> {
        self.memory.delete_store(name)?;
        self.flush(name)
    }

    fn add_record(&mut self, name: &str, data: &[u8]) -> JavaResult<i32> {
        let id = self.memory.add_record(name, data)?;
        self.flush(name)?;
        Ok(id)
    }

    fn get_record(&self, name: &str, record_id: i32) -> JavaResult<Vec<u8>> {
        self.memory.get_record(name, record_id)
    }

    fn record_count(&self, name: &str) -> JavaResult<i32> {
        self.memory.record_count(name)
    }

    fn contains(&self, name: &str) -> bool {
        self.memory.contains(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_ids_are_one_based() {
        let mut storage = MemoryRecordStorage::new();
        storage.open("qpset", true).unwrap();
        assert_eq!(storage.add_record("qpset", &[1, 2, 3]).unwrap(), 1);
        assert_eq!(storage.add_record("qpset", &[4]).unwrap(), 2);
        assert_eq!(storage.get_record("qpset", 1).unwrap(), vec![1, 2, 3]);
        assert!(storage.get_record("qpset", 0).is_err());
        assert!(storage.get_record("qpset", 3).is_err());
    }

    #[test]
    fn opening_without_create_fails_when_absent() {
        let mut storage = MemoryRecordStorage::new();
        assert!(storage.open("qpmrsp", false).is_err());
        assert!(storage.open("qpmrsp", true).is_ok());
        assert!(storage.contains("qpmrsp"));
    }

    /// `replaceRecordStore` deletes then recreates, so IDs restart at 1. The
    /// original swallows the delete failure when the store does not exist yet.
    #[test]
    fn replace_restarts_record_ids() {
        let mut storage = MemoryRecordStorage::new();
        let _ = storage.delete_store("qpset"); // first run: no store, ignored
        storage.open("qpset", true).unwrap();
        assert_eq!(storage.add_record("qpset", &[1]).unwrap(), 1);
        storage.close("qpset").unwrap();

        storage.delete_store("qpset").unwrap();
        storage.open("qpset", true).unwrap();
        assert_eq!(storage.add_record("qpset", &[2]).unwrap(), 1);
        assert_eq!(storage.record_count("qpset").unwrap(), 1);
    }

    fn scratch(label: &str) -> std::path::PathBuf {
        let base = std::env::temp_dir().join(format!(
            "stalker-rms-{label}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        base
    }

    /// A save written by one process is there for the next one. This is the
    /// whole point of the on-disk store, so it is asserted across two
    /// independent `FsRecordStorage` values rather than within one.
    #[test]
    fn records_survive_reopening() {
        let directory = scratch("survive");
        {
            let mut storage = FsRecordStorage::open_directory(&directory).unwrap();
            storage.open("qpmrsp", true).unwrap();
            storage
                .add_record("qpmrsp", &[0xDE, 0xAD, 0xBE, 0xEF])
                .unwrap();
            storage.close("qpmrsp").unwrap();
            storage.open("qpset", true).unwrap();
            storage.add_record("qpset", &[1]).unwrap();
            storage.add_record("qpset", &[]).unwrap();
            storage.close("qpset").unwrap();
        }

        let storage = FsRecordStorage::open_directory(&directory).unwrap();
        assert!(storage.contains("qpmrsp"));
        assert_eq!(
            storage.get_record("qpmrsp", 1).unwrap(),
            vec![0xDE, 0xAD, 0xBE, 0xEF]
        );
        // Including the empty record: a zero-length record is a record, and
        // dropping it would shift every later ID by one.
        assert_eq!(storage.record_count("qpset").unwrap(), 2);
        assert_eq!(storage.get_record("qpset", 2).unwrap(), Vec::<u8>::new());
        let _ = std::fs::remove_dir_all(&directory);
    }

    /// Deleting a store removes it from disk, so `replaceRecordStore` does not
    /// resurrect the old records on the next launch.
    #[test]
    fn deleting_a_store_removes_it_from_disk() {
        let directory = scratch("delete");
        {
            let mut storage = FsRecordStorage::open_directory(&directory).unwrap();
            storage.open("qppla", true).unwrap();
            storage.add_record("qppla", b"old").unwrap();
            storage.close("qppla").unwrap();
            storage.delete_store("qppla").unwrap();
            storage.open("qppla", true).unwrap();
            assert_eq!(storage.add_record("qppla", b"new").unwrap(), 1);
            storage.close("qppla").unwrap();
        }
        let storage = FsRecordStorage::open_directory(&directory).unwrap();
        assert_eq!(storage.record_count("qppla").unwrap(), 1);
        assert_eq!(storage.get_record("qppla", 1).unwrap(), b"new".to_vec());
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn an_open_store_cannot_be_deleted_until_every_handle_closes() {
        let mut storage = MemoryRecordStorage::new();
        storage.open("qpset", true).unwrap();
        storage.open("qpset", false).unwrap();
        assert!(storage.delete_store("qpset").is_err());
        storage.close("qpset").unwrap();
        assert!(storage.delete_store("qpset").is_err());
        storage.close("qpset").unwrap();
        storage.delete_store("qpset").unwrap();
    }

    /// The on-disk encoding round-trips exactly, including empty records and
    /// records whose bytes look like a length prefix.
    #[test]
    fn the_encoding_round_trips_byte_exactly() {
        let records = vec![
            Vec::new(),
            vec![0, 0, 0, 4],
            vec![0xFF; 300],
            b"qpmrsp".to_vec(),
        ];
        let encoded = encode_records(&records);
        assert_eq!(decode_records(&encoded), records);
        // And re-encoding the decode is the same bytes.
        assert_eq!(encode_records(&decode_records(&encoded)), encoded);
    }

    /// A write interrupted part-way loses the incomplete record and keeps the
    /// rest, rather than failing to load at all.
    #[test]
    fn a_truncated_file_keeps_the_complete_records() {
        let records = vec![b"first".to_vec(), b"second".to_vec()];
        let encoded = encode_records(&records);
        for cut in 1..encoded.len() {
            let decoded = decode_records(&encoded[..cut]);
            assert!(decoded.len() <= records.len());
            assert_eq!(decoded, records[..decoded.len()].to_vec());
        }
    }
}
