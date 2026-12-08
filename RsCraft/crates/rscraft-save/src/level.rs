//! `level.dat`: a gzip-compressed NBT compound whose `Data` child holds the
//! world settings (name, spawn, time, seed, generator).

use std::io::Read;
use std::path::Path;

use crate::error::{Error, Result};
use crate::nbt::{self, Tag};

/// Upper bound on a decompressed `level.dat`.
const MAX_DECOMPRESSED: usize = 64 * 1024 * 1024;

/// The parsed contents of a `level.dat` (the `Data` compound).
#[derive(Clone, Debug, PartialEq)]
pub struct LevelDat {
    /// The `Data` compound.
    pub data: Tag,
    /// Root tags other than `Data` (e.g. `DataVersion`), preserved on write.
    pub root_extra: Vec<(String, Tag)>,
}

impl LevelDat {
    /// A minimal but valid 1.8.9 `Data` compound, ready to be customised.
    pub fn new() -> Self {
        Self {
            data: Tag::Compound(vec![
                ("version".into(), Tag::Int(19133)),
                ("LevelName".into(), Tag::String("world".into())),
                ("SpawnX".into(), Tag::Int(0)),
                ("SpawnY".into(), Tag::Int(64)),
                ("SpawnZ".into(), Tag::Int(0)),
                ("Time".into(), Tag::Long(0)),
                ("DayTime".into(), Tag::Long(0)),
                ("LastPlayed".into(), Tag::Long(0)),
                ("SizeOnDisk".into(), Tag::Long(0)),
                ("RandomSeed".into(), Tag::Long(0)),
                ("generatorName".into(), Tag::String("flat".into())),
                ("generatorVersion".into(), Tag::Int(0)),
                ("MapFeatures".into(), Tag::Byte(0)),
                ("Difficulty".into(), Tag::Byte(1)),
                ("initialized".into(), Tag::Byte(1)),
            ]),
            root_extra: Vec::new(),
        }
    }

    /// Parse a `level.dat` from disk.
    pub fn read(path: &Path) -> Result<Self> {
        let raw = std::fs::read(path)?;
        Self::from_bytes(&raw)
    }

    /// Parse `level.dat` bytes, auto-detecting gzip, zlib or plain NBT.
    pub fn from_bytes(raw: &[u8]) -> Result<Self> {
        let decompressed = decompress_level(raw)?;
        let (_name, root) = nbt::from_bytes(&decompressed)?;
        let data = root
            .get("Data")
            .ok_or_else(|| Error::Corrupt("level.dat has no Data compound".into()))?
            .clone();
        if !matches!(data, Tag::Compound(_)) {
            return Err(Error::Corrupt("level.dat Data is not a compound".into()));
        }
        let root_extra = root
            .as_compound()
            .map(|entries| {
                entries
                    .iter()
                    .filter(|(key, _)| key != "Data")
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        Ok(Self { data, root_extra })
    }

    /// Serialise (gzip) into `level.dat` bytes.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut root = vec![("Data".into(), self.data.clone())];
        for (key, value) in &self.root_extra {
            if key != "Data" && !root.iter().any(|(existing, _)| existing == key) {
                root.push((key.clone(), value.clone()));
            }
        }
        let plain = nbt::to_bytes("", &Tag::Compound(root))?;
        crate::region::compress_gzip(&plain)
    }

    /// Write `level.dat` atomically (temp file + rename).
    pub fn write(&self, path: &Path) -> Result<()> {
        crate::region::atomic_write(path, &self.to_bytes()?)
    }

    /// World name (`LevelName`).
    pub fn level_name(&self) -> Option<&str> {
        self.data.get_str("LevelName")
    }

    /// Spawn point `(x, y, z)`.
    pub fn spawn(&self) -> Option<(i32, i32, i32)> {
        Some((
            self.data.get_i32("SpawnX")?,
            self.data.get_i32("SpawnY")?,
            self.data.get_i32("SpawnZ")?,
        ))
    }

    /// Total world time.
    pub fn time(&self) -> Option<i64> {
        self.data.get_i64("Time")
    }

    /// Time of day.
    pub fn day_time(&self) -> Option<i64> {
        self.data.get_i64("DayTime")
    }

    /// World seed.
    pub fn random_seed(&self) -> Option<i64> {
        self.data.get_i64("RandomSeed")
    }

    /// Anvil version (19133 for 1.8.9).
    pub fn version(&self) -> Option<i32> {
        self.data.get_i32("version")
    }

    /// Generator name, e.g. `flat` or `default`.
    pub fn generator_name(&self) -> Option<&str> {
        self.data.get_str("generatorName")
    }

    /// Read an `Int` field.
    pub fn get_i32(&self, key: &str) -> Option<i32> {
        self.data.get_i32(key)
    }

    /// Set an `Int` field.
    pub fn set_i32(&mut self, key: &str, value: i32) {
        self.data.insert(key, Tag::Int(value));
    }

    /// Read a `Long` field (also accepts `Int`).
    pub fn get_i64(&self, key: &str) -> Option<i64> {
        self.data.get_i64(key)
    }

    /// Set a `Long` field.
    pub fn set_i64(&mut self, key: &str, value: i64) {
        self.data.insert(key, Tag::Long(value));
    }

    /// Read a `String` field.
    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.data.get_str(key)
    }

    /// Set a `String` field.
    pub fn set_str(&mut self, key: &str, value: &str) {
        self.data.insert(key, Tag::String(value.to_owned()));
    }
}

impl Default for LevelDat {
    fn default() -> Self {
        Self::new()
    }
}

/// Decompress a `level.dat` blob, choosing the codec from its magic bytes.
fn decompress_level(raw: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let limit = MAX_DECOMPRESSED as u64 + 1;
    if raw.starts_with(&[0x1F, 0x8B]) {
        flate2::read::GzDecoder::new(raw)
            .take(limit)
            .read_to_end(&mut out)?;
    } else if raw.first() == Some(&0x78) {
        flate2::read::ZlibDecoder::new(raw)
            .take(limit)
            .read_to_end(&mut out)?;
    } else {
        out.extend_from_slice(raw);
    }
    if out.len() > MAX_DECOMPRESSED {
        return Err(Error::Corrupt("level.dat decompresses too large".into()));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_dat_round_trips_through_gzip() {
        let mut level = LevelDat::new();
        level.set_str("LevelName", "my world");
        level.set_i32("SpawnX", -17);
        level.set_i64("Time", 6_000);
        let bytes = level.to_bytes().unwrap();
        assert_eq!(&bytes[..2], &[0x1F, 0x8B], "writes gzip");
        let back = LevelDat::from_bytes(&bytes).unwrap();
        assert_eq!(back, level);
        assert_eq!(back.level_name(), Some("my world"));
        assert_eq!(back.spawn(), Some((-17, 64, 0)));
        assert_eq!(back.version(), Some(19133));
    }

    #[test]
    fn missing_data_is_an_error() {
        // A valid NBT compound without a Data child.
        let plain = nbt::to_bytes("", &Tag::Compound(vec![("Other".into(), Tag::Int(1))])).unwrap();
        let err = LevelDat::from_bytes(&plain).unwrap_err();
        assert!(matches!(err, Error::Corrupt(_)));
    }
}
