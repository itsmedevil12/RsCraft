//! RsCraft's world data: 1.8-style chunks of 16x256x16 blocks.
//!
//! Blocks are packed in a `u16` as `id << 4 | meta`, the 1.8 layout, with the
//! numeric ids 1.8 used (`stone` 1, `grass` 2, `dirt` 3, `bedrock` 7). Only the
//! four blocks this milestone needs are defined; nothing here is loaded from a
//! file, and this crate has no dependencies.
#![forbid(unsafe_code)]

pub mod block;
pub mod chunk;
pub mod flat;
pub mod world;

pub use block::Block;
pub use chunk::{CHUNK_HEIGHT, CHUNK_SECTIONS, CHUNK_SIZE, Chunk};
pub use world::{ChunkPos, World};
