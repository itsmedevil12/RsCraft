//! A world: a sparse map of chunks, addressed by block or chunk coordinates.
//!
//! Chunk coordinates are the block coordinate shifted right by 4, so `-1` is
//! in chunk `-1` and its local coordinate is 15 — the same wraparound 1.8 uses.

use crate::block::Block;
use crate::chunk::{CHUNK_HEIGHT, CHUNK_SIZE, Chunk, SECTION_HEIGHT};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ChunkPos {
    pub x: i32,
    pub z: i32,
}

impl ChunkPos {
    pub const fn new(x: i32, z: i32) -> Self {
        Self { x, z }
    }

    /// The chunk holding block `x`.
    pub const fn of(block_x: i32, block_z: i32) -> Self {
        Self::new(block_x >> 4, block_z >> 4)
    }
}

/// The chunk-local coordinate of a block coordinate (`& 15`, valid for
/// negatives).
#[inline]
pub const fn local(v: i32) -> usize {
    (v & (CHUNK_SIZE as i32 - 1)) as usize
}

#[derive(Default)]
pub struct World {
    chunks: HashMap<ChunkPos, Chunk>,
}

impl World {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, chunk: Chunk) {
        self.chunks
            .insert(ChunkPos::new(chunk.x(), chunk.z()), chunk);
    }

    pub fn chunk(&self, pos: ChunkPos) -> Option<&Chunk> {
        self.chunks.get(&pos)
    }

    pub fn chunk_mut(&mut self, pos: ChunkPos) -> Option<&mut Chunk> {
        self.chunks.get_mut(&pos)
    }

    pub fn chunks(&self) -> impl Iterator<Item = &Chunk> {
        self.chunks.values()
    }

    pub fn len(&self) -> usize {
        self.chunks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }

    /// The block at world `(x, y, z)`, or air where no chunk is loaded.
    pub fn get(&self, x: i32, y: i32, z: i32) -> Block {
        if !(0..CHUNK_HEIGHT as i32).contains(&y) {
            return Block::AIR;
        }
        match self.chunk(ChunkPos::of(x, z)) {
            Some(c) => c.get(local(x), y as usize, local(z)),
            None => Block::AIR,
        }
    }

    /// Whether a face of the block at `(x, y, z)` is hidden by what touches it.
    ///
    /// Below the world counts as solid, so the underside of the bottom layer is
    /// never drawn; above it and in an unloaded chunk counts as air, so a chunk
    /// with no neighbour shows its cut edge. Both are deliberate: it keeps the
    /// face count of a given world independent of load order.
    pub fn is_hidden_neighbour(&self, x: i32, y: i32, z: i32) -> bool {
        if y < 0 {
            return true;
        }
        self.get(x, y, z).is_opaque()
    }

    /// The section a block is in (`y >> 4`), for skipping empty work.
    #[inline]
    pub const fn section_of(y: i32) -> usize {
        (y as usize) / SECTION_HEIGHT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunk_positions_wrap_like_1_8() {
        assert_eq!(ChunkPos::of(0, 0), ChunkPos::new(0, 0));
        assert_eq!(ChunkPos::of(15, 15), ChunkPos::new(0, 0));
        assert_eq!(ChunkPos::of(16, 16), ChunkPos::new(1, 1));
        assert_eq!(ChunkPos::of(-1, -1), ChunkPos::new(-1, -1));
        assert_eq!(ChunkPos::of(-16, -16), ChunkPos::new(-1, -1));
        assert_eq!(ChunkPos::of(-17, -17), ChunkPos::new(-2, -2));
        assert_eq!(local(-1), 15);
        assert_eq!(local(0), 0);
        assert_eq!(local(16), 0);
    }

    #[test]
    fn unloaded_chunks_read_as_air() {
        let w = World::new();
        assert_eq!(w.get(1000, 64, -1000), Block::AIR);
        assert!(w.is_empty());
    }

    #[test]
    fn below_the_world_is_solid_above_is_air() {
        let w = World::new();
        // A face pointing down at y = -1 has nothing to hide it in 1.8 either,
        // but we treat below-world as solid so the bottom layer draws no face.
        assert!(w.is_hidden_neighbour(0, -1, 0));
        assert!(!w.is_hidden_neighbour(0, CHUNK_HEIGHT as i32, 0));
    }

    #[test]
    fn blocks_are_addressed_across_chunk_borders() {
        let mut w = World::new();
        let mut c = Chunk::new(0, 0);
        c.set(0, 64, 0, Block::STONE);
        w.insert(c);
        assert_eq!(w.get(0, 64, 0), Block::STONE);
        assert_eq!(w.get(-1, 64, 0), Block::AIR);
        assert!(w.is_hidden_neighbour(0, 64, 0)); // the stone above is opaque
    }
}
