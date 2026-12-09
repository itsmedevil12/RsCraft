//! Minecraft Java 1.8.9 overworld generation.
//!
//! The contract is one function: a world seed plus chunk coordinates in, a
//! `16 x 256 x 16` block array out, with every block packed as
//! `id << 4 | meta` the way 1.8 packs it.
//!
//! ```
//! use rscraft_worldgen::WorldGen;
//!
//! fn main() {
//!     let world = WorldGen::new(12345);
//!     let chunk = world.chunk(0, 0).expect("coordinates are in range");
//!     assert_eq!(chunk.blocks().len(), 65536);
//!     // Packed the 1.8 way: id << 4 | meta.
//!     assert_eq!(chunk.get(0, 0, 0).id(), 7); // bedrock
//! }
//! ```
//!
//! # What this is
//!
//! A clean-room generator built from published descriptions: Java's
//! specification for `java.util.Random`, Ken Perlin's improved noise, the
//! documented 1.8 biome list, and the documented 1.8 layer-seed constants.
//! No Minecraft code was decompiled, read or copied.
//!
//! Generation runs in the order 1.8 runs it:
//!
//! 1. [`biome`] picks a biome per column from a climate map.
//! 2. [`terrain`] turns octave noise into a height field and fills stone under
//!    it, water up to [`SEA_LEVEL`], bedrock at the bottom.
//! 3. [`surface`] replaces the top few blocks per biome: grass over dirt, sand
//!    over sandstone, snow, clay under water.
//! 4. [`caves`] carves tunnels out of the stone.
//!
//! # What it does not promise
//!
//! The same seed will not give you the same world as a vanilla server. That
//! needs the exact interior arithmetic of every generator, and the honest
//! inventory of what is and is not matched is `UNVERIFIED.md` next to this
//! crate. Read it before comparing against `/seed`.
//!
//! # Determinism
//!
//! Everything is a function of the seed and the chunk coordinates: no clocks,
//! no randomness from the environment, no global state, no iteration over a
//! `HashMap`. Two runs, two machines and two processes agree exactly, and
//! chunks can be generated in any order, in parallel, and still match.
#![forbid(unsafe_code)]

pub mod biome;
pub mod blocks;
pub mod caves;
pub mod caves_gen;
pub mod density;
pub mod generate;
pub mod layer;
pub mod noise;
pub mod simplex;
pub mod surface_layers;
pub mod png;
pub mod random;
pub mod ravines_gen;
pub mod surface;
pub mod terrain;

pub use biome::{Biome, BiomeSource, Climate};
pub use generate::{ChunkGenError, GeneratedChunk, WorldGen};
pub use random::JavaRandom;

/// The height 1.8 fills water to, i.e. y=63 is the top water block.
pub const SEA_LEVEL: i32 = 63;

/// The height of the world, in blocks.
pub const WORLD_HEIGHT: usize = 256;

/// The horizontal size of a chunk.
pub const CHUNK_SIZE: usize = 16;

/// Vanilla's `worldSeed`-derived offset for a chunk's own generator, used for
/// bedrock depth and cave placement.
///
/// 1.8 derives per-chunk seeds with `seed + x * 341873128712 + z * 132897987541`
/// and this is that expression.
pub fn chunk_seed(world_seed: i64, chunk_x: i32, chunk_z: i32) -> i64 {
    world_seed
        .wrapping_add(i64::from(chunk_x).wrapping_mul(341_873_128_712))
        .wrapping_add(i64::from(chunk_z).wrapping_mul(132_897_987_541))
}
