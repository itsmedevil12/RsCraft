//! A `WorldDir` points at a 1.8.9 save folder (`level.dat`, `region/`).

use std::path::{Path, PathBuf};

use crate::chunk::Chunk;
use crate::error::{Error, Result};
use crate::level::LevelDat;
use crate::region::{self, Region, RegionFile};

/// A Minecraft save directory.
#[derive(Clone, Debug)]
pub struct WorldDir {
    root: PathBuf,
}

impl WorldDir {
    /// Point at `root`; the directory must exist.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self> {
        let root = root.into();
        if !root.is_dir() {
            return Err(Error::Corrupt(format!(
                "world directory does not exist: {}",
                root.display()
            )));
        }
        Ok(Self { root })
    }

    /// The save folder.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Read `level.dat`.
    pub fn level_dat(&self) -> Result<LevelDat> {
        LevelDat::read(&self.root.join("level.dat"))
    }

    /// Path of the region file for `(rx, rz)`.
    pub fn region_path(&self, rx: i32, rz: i32) -> PathBuf {
        self.root.join("region").join(format!("r.{rx}.{rz}.mca"))
    }

    /// Every region file present, as `(rx, rz, path)`, sorted.
    pub fn region_files(&self) -> Result<Vec<(i32, i32, PathBuf)>> {
        let dir = self.root.join("region");
        if !dir.is_dir() {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        for entry in std::fs::read_dir(&dir)? {
            let path = entry?.path();
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                if let Some((rx, rz)) = region::parse_region_filename(name) {
                    out.push((rx, rz, path));
                }
            }
        }
        out.sort();
        Ok(out)
    }

    /// Load region `(rx, rz)`, or `None` if it has no file.
    pub fn load_region(&self, rx: i32, rz: i32) -> Result<Option<Region>> {
        region::load_region(&self.region_path(rx, rz))
    }

    /// The chunk at absolute chunk coordinates `(cx, cz)`, if stored.
    pub fn chunk(&self, cx: i32, cz: i32) -> Result<Option<Chunk>> {
        let (rx, rz) = region::region_of(cx, cz);
        let path = self.region_path(rx, rz);
        if !path.exists() {
            return Ok(None);
        }
        let file = RegionFile::open(&path)?;
        file.read_chunk(region::index_of(cx, cz))
    }

    /// Visit every chunk in the world, calling `f` for each.
    ///
    /// Returns the number of chunks visited. A single corrupt chunk stops the
    /// walk with an error; use [`WorldDir::region_files`] plus
    /// [`Region::from_file_lenient`] to tolerate individual bad chunks.
    pub fn for_each_chunk<F>(&self, mut f: F) -> Result<usize>
    where
        F: FnMut(&Chunk) -> Result<()>,
    {
        let mut count = 0;
        for (_rx, _rz, path) in self.region_files()? {
            let (region, errors) = Region::from_file_lenient(&path)?;
            if let Some((index, err)) = errors.into_iter().next() {
                return Err(Error::Corrupt(format!(
                    "{} chunk {index}: {err}",
                    path.display()
                )));
            }
            for index in region.indices() {
                if let Some(chunk) = region.get(index) {
                    f(chunk)?;
                    count += 1;
                }
            }
        }
        Ok(count)
    }
}
