//! Region (`.mca`) files: a 32x32 grid of chunks sharing one file.
//!
//! Layout: 4096 bytes of location entries, 4096 bytes of timestamps, then chunk
//! payloads in 4096-byte sectors. Each location entry is `(offset << 8) |
//! sector_count` with `offset` counted in 4096-byte sectors from the file start.
//! A chunk sector begins with a 4-byte big-endian length (the bytes after it),
//! one compression-id byte (1 gzip, 2 zlib, 3 none) and the compressed NBT.
//!
//! Writing a region is done by building the whole file in memory and replacing
//! the destination with a temporary file and `rename`, so a crash can never
//! leave a half-written region behind.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use crate::chunk::Chunk;
use crate::error::{Error, Result};

/// Bytes per region sector.
pub const SECTOR: usize = 4096;
/// Sectors reserved for the two header tables.
pub const HEADER_SECTORS: usize = 2;
/// Chunks per region edge.
pub const REGION_SIDE: usize = 32;
/// Chunks per region file.
pub const CHUNKS_PER_REGION: usize = REGION_SIDE * REGION_SIDE;
/// Compression id: gzip.
pub const COMPRESSION_GZIP: u8 = 1;
/// Compression id: zlib/deflate.
pub const COMPRESSION_ZLIB: u8 = 2;
/// Compression id: stored uncompressed.
pub const COMPRESSION_NONE: u8 = 3;

/// Upper bound on a decompressed chunk, to bound a corrupt or hostile stream.
const MAX_DECOMPRESSED: usize = 64 * 1024 * 1024;

/// Region coordinates that contain chunk `(cx, cz)`.
pub fn region_of(cx: i32, cz: i32) -> (i32, i32) {
    (cx >> 5, cz >> 5)
}

/// Index (0..1024) of chunk `(cx, cz)` inside its region file.
pub fn index_of(cx: i32, cz: i32) -> usize {
    ((cz & 31) * REGION_SIDE as i32 + (cx & 31)) as usize
}

/// Chunk coordinates of `index` inside region `(rx, rz)`.
pub fn chunk_of(rx: i32, rz: i32, index: usize) -> (i32, i32) {
    let lx = (index % REGION_SIDE) as i32;
    let lz = (index / REGION_SIDE) as i32;
    (rx * REGION_SIDE as i32 + lx, rz * REGION_SIDE as i32 + lz)
}

/// Parse `r.<x>.<z>.mca` into its region coordinates.
pub fn parse_region_filename(name: &str) -> Option<(i32, i32)> {
    let stem = name.strip_suffix(".mca")?;
    let mut parts = stem.split('.');
    if parts.next()? != "r" {
        return None;
    }
    let x = parts.next()?.parse().ok()?;
    let z = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((x, z))
}

/// A region file opened for reading.
#[derive(Debug)]
pub struct RegionFile {
    rx: i32,
    rz: i32,
    locations: Vec<u32>,
    timestamps: Vec<u32>,
    data: Vec<u8>,
}

impl RegionFile {
    /// Open and validate the header of a region file.
    pub fn open(path: &Path) -> Result<Self> {
        let (rx, rz) = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(parse_region_filename)
            .ok_or_else(|| Error::BadRegion(format!("not a region filename: {path:?}")))?;
        let data = fs::read(path)?;
        Self::from_bytes(rx, rz, data)
    }

    /// Build a reader from region coordinates and the raw file bytes.
    pub fn from_bytes(rx: i32, rz: i32, data: Vec<u8>) -> Result<Self> {
        if data.len() < HEADER_SECTORS * SECTOR {
            return Err(Error::BadRegion(format!(
                "region header needs {} bytes, file is {}",
                HEADER_SECTORS * SECTOR,
                data.len()
            )));
        }
        let mut locations = Vec::with_capacity(CHUNKS_PER_REGION);
        let mut timestamps = Vec::with_capacity(CHUNKS_PER_REGION);
        for i in 0..CHUNKS_PER_REGION {
            let o = i * 4;
            locations.push(u32::from_be_bytes([
                data[o],
                data[o + 1],
                data[o + 2],
                data[o + 3],
            ]));
            timestamps.push(u32::from_be_bytes([
                data[SECTOR + o],
                data[SECTOR + o + 1],
                data[SECTOR + o + 2],
                data[SECTOR + o + 3],
            ]));
        }
        Ok(Self {
            rx,
            rz,
            locations,
            timestamps,
            data,
        })
    }

    /// Region coordinates.
    pub fn coords(&self) -> (i32, i32) {
        (self.rx, self.rz)
    }

    /// Indices that contain a chunk.
    pub fn occupied(&self) -> impl Iterator<Item = usize> + '_ {
        (0..CHUNKS_PER_REGION).filter(move |&i| self.locations[i] != 0)
    }

    /// Stored timestamp for `index` (0 if absent).
    pub fn timestamp(&self, index: usize) -> u32 {
        self.timestamps.get(index).copied().unwrap_or(0)
    }

    /// Read and decompress chunk NBT bytes at `index`, or `None` if empty.
    pub fn read_chunk_bytes(&self, index: usize) -> Result<Option<Vec<u8>>> {
        let loc = self.locations[index];
        if loc == 0 {
            return Ok(None);
        }
        let offset = (loc >> 8) as usize * SECTOR;
        let sectors = (loc & 0xFF) as usize;
        if sectors == 0 {
            return Err(Error::BadRegion(format!(
                "chunk {index} has a location but zero sectors"
            )));
        }
        if offset < HEADER_SECTORS * SECTOR || offset + 4 > self.data.len() {
            return Err(Error::BadRegion(format!(
                "chunk {index} offset {offset} outside file ({} bytes)",
                self.data.len()
            )));
        }
        let length = u32::from_be_bytes([
            self.data[offset],
            self.data[offset + 1],
            self.data[offset + 2],
            self.data[offset + 3],
        ]) as usize;
        if length == 0 {
            return Err(Error::BadRegion(format!("chunk {index} has zero length")));
        }
        let end = offset + 4 + length;
        if end > self.data.len() {
            return Err(Error::BadRegion(format!(
                "chunk {index} runs past end of file"
            )));
        }
        let compression = self.data[offset + 4];
        let payload = &self.data[offset + 5..end];
        Ok(Some(decompress(compression, payload)?))
    }

    /// Read and parse chunk `index`, or `None` if empty.
    pub fn read_chunk(&self, index: usize) -> Result<Option<Chunk>> {
        match self.read_chunk_bytes(index)? {
            Some(bytes) => Ok(Some(Chunk::from_bytes(&bytes)?)),
            None => Ok(None),
        }
    }
}

/// Decompress a chunk payload by its compression id.
pub fn decompress(compression: u8, data: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    match compression {
        COMPRESSION_GZIP => {
            let mut d = flate2::read::GzDecoder::new(data).take(MAX_DECOMPRESSED as u64 + 1);
            d.read_to_end(&mut out)?;
        }
        COMPRESSION_ZLIB => {
            let mut d = flate2::read::ZlibDecoder::new(data).take(MAX_DECOMPRESSED as u64 + 1);
            d.read_to_end(&mut out)?;
        }
        COMPRESSION_NONE => return Ok(data.to_vec()),
        other => return Err(Error::UnsupportedCompression(other)),
    }
    if out.len() > MAX_DECOMPRESSED {
        return Err(Error::Corrupt(format!(
            "chunk decompresses larger than {MAX_DECOMPRESSED} bytes"
        )));
    }
    Ok(out)
}

/// zlib-compress `data` (the format vanilla writes chunk sections in).
pub fn compress_zlib(data: &[u8]) -> Result<Vec<u8>> {
    let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    e.write_all(data)?;
    Ok(e.finish()?)
}

/// gzip-compress `data` (the format of `level.dat`).
pub fn compress_gzip(data: &[u8]) -> Result<Vec<u8>> {
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    e.write_all(data)?;
    Ok(e.finish()?)
}

/// One chunk stored in an editable [`Region`].
#[derive(Clone, Debug)]
pub struct StoredChunk {
    /// The chunk data.
    pub chunk: Chunk,
    /// Unix timestamp shown in the region header.
    pub timestamp: u32,
}

/// An editable, in-memory region file.
#[derive(Clone, Debug, Default)]
pub struct Region {
    /// Region X.
    pub rx: i32,
    /// Region Z.
    pub rz: i32,
    chunks: BTreeMap<usize, StoredChunk>,
}

impl Region {
    /// A new, empty region at `(rx, rz)`.
    pub fn new(rx: i32, rz: i32) -> Self {
        Self {
            rx,
            rz,
            chunks: BTreeMap::new(),
        }
    }

    /// Load every chunk from a region file (strict: one bad chunk fails all).
    pub fn from_file(path: &Path) -> Result<Self> {
        let (region, errors) = Self::from_file_lenient(path)?;
        if let Some((index, err)) = errors.into_iter().next() {
            return Err(Error::Corrupt(format!(
                "region {path:?} chunk {index} failed: {err}"
            )));
        }
        Ok(region)
    }

    /// Load every readable chunk, returning per-chunk errors for the rest.
    pub fn from_file_lenient(path: &Path) -> Result<(Self, Vec<(usize, Error)>)> {
        let file = RegionFile::open(path)?;
        let (rx, rz) = file.coords();
        let mut region = Region::new(rx, rz);
        let mut errors = Vec::new();
        for index in file.occupied() {
            match file.read_chunk(index) {
                Ok(Some(chunk)) => {
                    region.chunks.insert(
                        index,
                        StoredChunk {
                            chunk,
                            timestamp: file.timestamp(index),
                        },
                    );
                }
                Ok(None) => {}
                Err(err) => errors.push((index, err)),
            }
        }
        Ok((region, errors))
    }

    /// Number of chunks held.
    pub fn len(&self) -> usize {
        self.chunks.len()
    }

    /// Whether the region holds no chunks.
    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }

    /// Indices held, ascending.
    pub fn indices(&self) -> impl Iterator<Item = usize> + '_ {
        self.chunks.keys().copied()
    }

    /// Borrow the chunk at `index`.
    pub fn get(&self, index: usize) -> Option<&Chunk> {
        self.chunks.get(&index).map(|c| &c.chunk)
    }

    /// Insert or replace the chunk at `index`.
    pub fn set(&mut self, index: usize, chunk: Chunk, timestamp: u32) {
        self.chunks.insert(index, StoredChunk { chunk, timestamp });
    }

    /// Remove the chunk at `index`.
    pub fn remove(&mut self, index: usize) -> Option<Chunk> {
        self.chunks.remove(&index).map(|c| c.chunk)
    }

    /// Insert a chunk given absolute chunk coordinates, updating `xPos`/`zPos`.
    pub fn insert_chunk(
        &mut self,
        cx: i32,
        cz: i32,
        mut chunk: Chunk,
        timestamp: u32,
    ) -> Result<()> {
        if region_of(cx, cz) != (self.rx, self.rz) {
            return Err(Error::OutOfRange(format!(
                "chunk ({cx},{cz}) does not belong to region ({},{})",
                self.rx, self.rz
            )));
        }
        chunk.x = cx;
        chunk.z = cz;
        self.set(index_of(cx, cz), chunk, timestamp);
        Ok(())
    }

    /// Build the region file bytes: header, timestamps and padded chunk sectors.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut body: Vec<u8> = Vec::new();
        let mut locations = vec![0u32; CHUNKS_PER_REGION];
        let mut timestamps = vec![0u32; CHUNKS_PER_REGION];
        let mut next_sector = HEADER_SECTORS;

        for (&index, stored) in &self.chunks {
            let nbt = stored.chunk.to_bytes()?;
            let compressed = compress_zlib(&nbt)?;
            let length = compressed.len() + 1; // + compression byte
            let mut blob = Vec::with_capacity(length + 4);
            blob.extend_from_slice(&(length as u32).to_be_bytes());
            blob.push(COMPRESSION_ZLIB);
            blob.extend_from_slice(&compressed);

            let sectors = blob.len().div_ceil(SECTOR);
            if sectors > 0xFF {
                return Err(Error::OutOfRange(format!(
                    "chunk {index} needs {sectors} sectors (max 255)"
                )));
            }
            locations[index] = ((next_sector as u32) << 8) | sectors as u32;
            timestamps[index] = stored.timestamp;
            next_sector += sectors;

            blob.resize(sectors * SECTOR, 0);
            body.extend_from_slice(&blob);
        }

        let mut out = Vec::with_capacity(HEADER_SECTORS * SECTOR + body.len());
        for loc in &locations {
            out.extend_from_slice(&loc.to_be_bytes());
        }
        for ts in &timestamps {
            out.extend_from_slice(&ts.to_be_bytes());
        }
        out.extend_from_slice(&body);
        Ok(out)
    }

    /// Write the region atomically (temp file + rename) to `path`.
    pub fn write_to(&self, path: &Path) -> Result<()> {
        atomic_write(path, &self.to_bytes()?)
    }
}

/// Read the region file at `path`, returning `None` when it does not exist.
pub fn load_region(path: &Path) -> Result<Option<Region>> {
    if !path.exists() {
        return Ok(None);
    }
    Region::from_file(path).map(Some)
}

/// Replace (or create) a single chunk in the region file at `path`, atomically.
///
/// The whole region is rebuilt in memory and swapped in by rename, so readers
/// never observe a partially written file.
pub fn write_chunk_atomic(path: &Path, chunk: &Chunk, timestamp: u32) -> Result<()> {
    let (rx, rz) = region_of(chunk.x, chunk.z);
    let mut region = match load_region(path)? {
        Some(r) if r.coords() == (rx, rz) => r,
        Some(_) | None => Region::new(rx, rz),
    };
    region.insert_chunk(chunk.x, chunk.z, chunk.clone(), timestamp)?;
    region.write_to(path)
}

impl Region {
    /// Region coordinates.
    pub fn coords(&self) -> (i32, i32) {
        (self.rx, self.rz)
    }
}

/// Write `bytes` to `path` by way of a sibling temp file and `rename`.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let tmp = temp_path(path);
    {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    match fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(Error::Io(e))
        }
    }
}

/// A unique sibling path for the temporary file used by [`atomic_write`].
fn temp_path(path: &Path) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("region.mca");
    path.with_file_name(format!(".{name}.tmp.{}.{n}", std::process::id()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn region_and_index_math_matches_vanilla() {
        assert_eq!(region_of(0, 0), (0, 0));
        assert_eq!(region_of(-19, 0), (-1, 0));
        assert_eq!(index_of(-19, 0), 13);
        assert_eq!(chunk_of(-1, 0, 13), (-19, 0));
        assert_eq!(index_of(31, 31), 1023);
        assert_eq!(chunk_of(0, 0, 1023), (31, 31));
    }

    #[test]
    fn filename_parsing() {
        assert_eq!(parse_region_filename("r.0.0.mca"), Some((0, 0)));
        assert_eq!(parse_region_filename("r.-3.7.mca"), Some((-3, 7)));
        assert_eq!(parse_region_filename("nope.mca"), None);
        assert_eq!(parse_region_filename("r.1.mca"), None);
    }

    #[test]
    fn region_round_trips_chunks() {
        let mut chunk = Chunk::new(2, 3);
        chunk.set_block(1, 1, 1, 1, 0).unwrap();
        let mut region = Region::new(0, 0);
        region.insert_chunk(2, 3, chunk.clone(), 12345).unwrap();

        let bytes = region.to_bytes().unwrap();
        assert_eq!(bytes.len() % SECTOR, 0);

        let file = RegionFile::from_bytes(0, 0, bytes).unwrap();
        let back = file.read_chunk(index_of(2, 3)).unwrap().unwrap();
        assert_eq!(back, chunk);
        assert_eq!(file.timestamp(index_of(2, 3)), 12345);
    }

    #[test]
    fn corrupt_header_is_rejected() {
        let err = RegionFile::from_bytes(0, 0, vec![0u8; 10]).unwrap_err();
        assert!(matches!(err, Error::BadRegion(_)));
    }

    #[test]
    fn truncated_chunk_is_rejected() {
        let mut chunk = Chunk::new(0, 0);
        chunk.set_block(0, 0, 0, 1, 0).unwrap();
        let mut region = Region::new(0, 0);
        region.insert_chunk(0, 0, chunk, 0).unwrap();
        let bytes = region.to_bytes().unwrap();
        // Chop the tail so the length field points past the end.
        let truncated = bytes[..bytes.len() - SECTOR].to_vec();
        let file = RegionFile::from_bytes(0, 0, truncated).unwrap();
        assert!(file.read_chunk_bytes(0).is_err());
    }

    #[test]
    fn unknown_compression_is_rejected() {
        let err = decompress(7, &[0, 0]).unwrap_err();
        assert!(matches!(err, Error::UnsupportedCompression(7)));
    }
}
