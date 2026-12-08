//! 1.8.9 block light and sky light for RsCraft.
//!
//! The crate owns the light arrays (4 bits per block, one sky and one block
//! nibble array per chunk) and reads the world through a small trait,
//! [`LightBlocks`]. It has no renderer dependency: a renderer only has to read
//! [`LightEngine::sky`] / [`LightEngine::block_light`] (or the raw nibbles) and
//! decide what to do with them.
//!
//! # Using it
//!
//! ```no_run
//! use rscraft_light::{LightEngine, LightBlocks, SimpleWorld};
//! # fn main() {
//! let mut world = SimpleWorld::new(0, 255);
//! world.add_chunk(0, 0);
//! world.set_block(8, 64, 8, 89, 0, 15, 15); // glowstone
//!
//! let mut engine = LightEngine::new();
//! engine.relight_all(&world);
//! assert_eq!(engine.block_light(8, 64, 8), 15);
//!
//! // Place/break: mutate the world first, then tell the engine.
//! world.remove_block(8, 64, 8);
//! engine.on_block_changed(&world, 8, 64, 8);
//! assert_eq!(engine.block_light(8, 64, 8), 0);
//! # }
//! ```
//!
//! For the real world, `rscraft_light::LightBlocks` is implemented for
//! `rscraft_world::World`, so `engine.relight_all(&world)` works directly.
//!
//! # What is modelled
//!
//! * **Sky light.** Each column starts at 15 at the top and stays 15 while it is
//!   open. Once it passes an obstruction, open air costs 1 per block and a block
//!   costs its opacity (water 3, leaves 1, opaque 15). This is 1.8's
//!   `Chunk.generateSkylightMap`.
//! * **Block light.** Emitters seed their own level; every orthogonal step
//!   attenuates by `max(opacity, 1)`. Air therefore carries light 1 block per
//!   level, as in the game.
//! * **Incremental updates.** A changed block is handled by removing the old
//!   contribution (a removal flood fill that also re-seeds any independent
//!   source it clears) and then adding the new source and the hole's boundaries.
//!   The sky path also recomputes the changed column's direct sunlight.
//! * **Chunk borders.** Queues and storage use world coordinates, so a flood
//!   fill crosses into a loaded neighbour. `load_chunk` seeds the new chunk from
//!   the existing neighbour borders; `unload_chunk` relights what remains.
//!
//! Incremental results are compared against a full [`LightEngine::relight_all`]
//! in the tests.

#![forbid(unsafe_code)]

mod engine;
mod storage;
mod world;

pub use engine::LightEngine;
pub use storage::{CHUNK_BLOCKS, LightChunk, NIBBLE_BYTES};
pub use world::{LightBlocks, SimpleWorld};

/// The maximum light value, 1.8's 4-bit range.
pub const MAX_LIGHT: u8 = 15;

/// Which of the two light fields to read or write.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LightKind {
    /// Sunlight, seeded from the top of each column.
    Sky,
    /// Light emitted by blocks.
    Block,
}
