//! Where asset bytes come from.
//!
//! The real thing is a ZIP (`Jar`), but the parsers only need "read this entry
//! by name". Keeping that as a trait means the whole bake can be tested against
//! an in-memory jar with no download, no disk and no Mojang content.

use std::collections::BTreeMap;

use crate::Result;

/// A read-only view of a pack: entry name → bytes.
///
/// Names are the full paths inside the jar, e.g.
/// `assets/minecraft/models/block/stone.json`.
pub trait AssetSource {
    /// Read one entry, or `Ok(None)` when the entry does not exist.
    fn read(&mut self, name: &str) -> Result<Option<Vec<u8>>>;
}

/// An in-memory source. Tests build the smallest jar that exercises a path.
#[derive(Clone, Debug, Default)]
pub struct MemoryAssets {
    files: BTreeMap<String, Vec<u8>>,
}

impl MemoryAssets {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add or replace an entry.
    pub fn insert(&mut self, name: impl Into<String>, bytes: impl Into<Vec<u8>>) -> &mut Self {
        self.files.insert(name.into(), bytes.into());
        self
    }

    /// Add a UTF-8 JSON entry.
    pub fn insert_str(&mut self, name: impl Into<String>, text: &str) -> &mut Self {
        self.insert(name, text.as_bytes().to_vec())
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.files.keys().map(String::as_str)
    }
}

impl AssetSource for MemoryAssets {
    fn read(&mut self, name: &str) -> Result<Option<Vec<u8>>> {
        Ok(self.files.get(name).cloned())
    }
}
