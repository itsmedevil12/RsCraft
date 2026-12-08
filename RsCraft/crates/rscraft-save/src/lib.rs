//! Minecraft Java **1.8.9** world saving: the Anvil format.
//!
//! This crate reads and writes the on-disk save format used by a 1.8.9 server:
//!
//! * [`nbt`] — big-endian NBT for every tag type, with depth and length guards
//!   so corrupt input errors instead of panicking or over-allocating.
//! * [`chunk`] — [`Chunk`] and [`Section`], exposing `Blocks`, `Data`, `Add`,
//!   `BlockLight`, `SkyLight`, the 16x16 height map and the 16x16 biomes.
//! * [`region`] — region (`.mca`) files: header/sector parsing, zlib/gzip/none
//!   compression, and atomic whole-file rewrites (temp file + `rename`).
//! * [`level`] — the gzip-compressed `level.dat` (`Data` compound).
//! * [`world`] — [`WorldDir`], a save folder (`level.dat` + `region/`).
//!
//! ## Guarantees
//!
//! * **Round-trip.** Parsing then serialising a chunk or `level.dat` preserves
//!   every field this crate models, including 12-bit block ids (`Add` array),
//!   nibble metadata, block/sky light, biomes and the height map. It also
//!   preserves what it does not model: `Entities`, `TileEntities`,
//!   `TileTicks`, and unknown tags at the chunk root, `Level`, section and
//!   `level.dat` root levels. Editing a block therefore cannot drop a chest's
//!   items or a future save-format field.
//! * **Never panics on bad data.** Truncated regions, impossible lengths,
//!   unknown compression ids, non-UTF-8 names and over-deep nesting all return
//!   [`Error`].
//! * **Atomic writes where possible.** [`Region::write_to`],
//!   [`region::write_chunk_atomic`] and [`LevelDat::write`] build the new bytes
//!   in memory and swap them in with a sibling temp file and `rename`, which is
//!   atomic on POSIX filesystems, so a crash cannot leave a half-written file.
//!
//! The crate depends only on `flate2` (zlib/gzip) and uses no `unsafe` code.
//!
//! ```
//! use rscraft_save::{Chunk, Region, region};
//!
//! // Build a chunk, store it, and read it back byte-for-byte.
//! let mut chunk = Chunk::new(2, -1);
//! chunk.set_block(0, 64, 0, 1, 0).unwrap();
//!
//! let mut region = Region::new(0, -1);
//! region.insert_chunk(2, -1, chunk.clone(), 0).unwrap();
//! let bytes = region.to_bytes().unwrap();
//!
//! let file = region::RegionFile::from_bytes(0, -1, bytes).unwrap();
//! let back = file.read_chunk(region::index_of(2, -1)).unwrap().unwrap();
//! assert_eq!(back, chunk);
//! ```

#![forbid(unsafe_code)]

pub mod chunk;
mod error;
pub mod level;
pub mod nbt;
pub mod region;
pub mod world;

pub use chunk::{CHUNK_HEIGHT, CHUNK_SIDE, Chunk, SECTION_COUNT, Section};
pub use error::{Error, NbtError, Result};
pub use level::LevelDat;
pub use nbt::{Tag, TagType};
pub use region::{Region, RegionFile};
pub use world::WorldDir;
