//! Reading entries out of the 1.8.9 client jar without extracting it.
//!
//! A jar is a ZIP with `assets/minecraft/{blockstates,models,textures}` inside.
//! Entry names are case-sensitive, as they are in the game.

use std::fs::File;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::source::AssetSource;

/// An open client jar.
pub struct Jar {
    path: PathBuf,
    archive: zip::ZipArchive<File>,
}

impl Jar {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        let file = File::open(&path)?;
        let archive = zip::ZipArchive::new(file)?;
        Ok(Self { path, archive })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Read one entry, or `None` if the jar has no such entry.
    pub fn try_read(&mut self, name: &str) -> Result<Option<Vec<u8>>> {
        use std::io::Read as _;

        let mut entry = match self.archive.by_name(name) {
            Ok(entry) => entry,
            Err(zip::result::ZipError::FileNotFound) => return Ok(None),
            Err(e) => return Err(Error::Jar(format!("{name}: {e}"))),
        };
        let mut bytes = Vec::with_capacity(entry.size() as usize);
        entry
            .read_to_end(&mut bytes)
            .map_err(|e| Error::Jar(format!("{name}: {e}")))?;
        Ok(Some(bytes))
    }

    /// Read one entry, failing when it does not exist.
    pub fn read_entry(&mut self, name: &str) -> Result<Vec<u8>> {
        self.try_read(name)?
            .ok_or_else(|| Error::Asset(format!("{name} is not in {}", self.path.display())))
    }
}

impl AssetSource for Jar {
    fn read(&mut self, name: &str) -> Result<Option<Vec<u8>>> {
        self.try_read(name)
    }
}
