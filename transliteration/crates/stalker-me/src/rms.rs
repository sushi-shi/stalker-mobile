//! `javax.microedition.rms`: the record stores the game persists into.
//!
//! Three stores, all unversioned fixed-order byte streams: `qpset` (sound,
//! vibration, player count), `qppla` (profile names), and `qpmrsp` (the save).
//! The layout *is* the format, so this layer only moves bytes -- the schema
//! lives in the game.

use stalker_jvm::JavaResult;
use stalker_platform::RecordStorage;

/// `RecordStore`, bound to a store name and a backing `RecordStorage`.
pub struct RecordStore<'a> {
    name: String,
    storage: &'a mut dyn RecordStorage,
}

impl<'a> RecordStore<'a> {
    /// `RecordStore.openRecordStore(String, boolean)`.
    pub fn open(
        storage: &'a mut dyn RecordStorage,
        name: &str,
        create_if_necessary: bool,
    ) -> JavaResult<Self> {
        storage.open(name, create_if_necessary)?;
        Ok(Self {
            name: name.to_string(),
            storage,
        })
    }

    /// `RecordStore.deleteRecordStore(String)`.
    ///
    /// Errors when the store is absent, which is why `replaceRecordStore`
    /// wraps it -- on a first save there is nothing to delete and the original
    /// swallows the failure and prints a message.
    pub fn delete(storage: &mut dyn RecordStorage, name: &str) -> JavaResult<()> {
        storage.delete_store(name)
    }

    /// `addRecord(byte[], int, int)`. Record IDs are one-based.
    pub fn add_record(&mut self, data: &[u8]) -> JavaResult<i32> {
        self.storage.add_record(&self.name, data)
    }

    /// `getRecord(int)`.
    pub fn get_record(&self, record_id: i32) -> JavaResult<Vec<u8>> {
        self.storage.get_record(&self.name, record_id)
    }

    /// `getNumRecords()`.
    pub fn record_count(&self) -> JavaResult<i32> {
        self.storage.record_count(&self.name)
    }

    /// `closeRecordStore()`.
    pub fn close(self) -> JavaResult<()> {
        self.storage.close(&self.name)
    }
}

/// `ResourceManager.replaceRecordStore(byte[], String)`.
///
/// Deletes the store and recreates it with a single record, so IDs restart at
/// 1 every save. A missing store on the delete is expected on the first save
/// and is reported rather than propagated, matching the original's
/// catch-and-print.
pub fn replace_record_store(storage: &mut dyn RecordStorage, name: &str, record: &[u8]) {
    if let Err(error) = storage.delete_store(name) {
        // The original prints "Saving data/ delating old store/ exception:
        // there is no store<name>" here and continues.
        eprintln!(
            "stalker-me: saving data/ deleting old store/ exception: there is no store{name}: {error}"
        );
    }
    let written = storage.open(name, true).and_then(|()| {
        storage.add_record(name, record)?;
        storage.close(name)
    });
    if let Err(error) = written {
        // `replaceRecordStore` catches the outer RecordStoreException too;
        // callers never observe a failed replacement as an exception.
        eprintln!("stalker-me: replaceRecordStore({name}): {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stalker_platform::MemoryRecordStorage;

    #[test]
    fn replace_restarts_record_ids_each_save() {
        let mut storage = MemoryRecordStorage::new();

        replace_record_store(&mut storage, "qpmrsp", &[1, 2, 3]);
        assert_eq!(storage.record_count("qpmrsp").unwrap(), 1);
        assert_eq!(storage.get_record("qpmrsp", 1).unwrap(), vec![1, 2, 3]);

        replace_record_store(&mut storage, "qpmrsp", &[9]);
        assert_eq!(storage.record_count("qpmrsp").unwrap(), 1);
        assert_eq!(storage.get_record("qpmrsp", 1).unwrap(), vec![9]);
    }

    #[test]
    fn the_first_save_tolerates_a_missing_store() {
        let mut storage = MemoryRecordStorage::new();
        assert!(!storage.contains("qpset"));
        replace_record_store(&mut storage, "qpset", &[1, 1, 1]);
        assert!(storage.contains("qpset"));
    }

    #[test]
    fn opening_without_create_fails_when_absent() {
        let mut storage = MemoryRecordStorage::new();
        assert!(RecordStore::open(&mut storage, "qppla", false).is_err());
        RecordStore::open(&mut storage, "qppla", true)
            .unwrap()
            .close()
            .unwrap();
    }
}
