//! The flat world this milestone starts on.
//!
//! Layers, bottom up, in 1.8 block ids: bedrock at y 0, two of stone, two of
//! dirt, grass last. Six solid layers, so the surface is at y 6 (the grass block
//! occupies y 5).

use crate::block::{Block, ID_BEDROCK, ID_DIRT, ID_GRASS, ID_STONE};
use crate::chunk::{CHUNK_SIZE, Chunk};
use crate::world::{ChunkPos, World};

/// `(block id, layers)`, bottom up.
pub const FLAT_LAYERS: &[(u16, usize)] =
    &[(ID_BEDROCK, 1), (ID_STONE, 2), (ID_DIRT, 2), (ID_GRASS, 1)];

/// How many layers the flat world is, top layer included.
pub const FLAT_HEIGHT: usize = 6;

/// The block of the flat world at local y, air above it.
pub fn flat_block(y: usize) -> Block {
    let mut bottom = 0usize;
    for &(id, count) in FLAT_LAYERS {
        let top = bottom + count;
        if y < top {
            return Block::new(id, 0);
        }
        bottom = top;
    }
    Block::AIR
}

/// One flat chunk at `pos`.
pub fn flat_chunk(pos: ChunkPos) -> Chunk {
    let mut chunk = Chunk::new(pos.x, pos.z);
    for y in 0..FLAT_HEIGHT {
        let block = flat_block(y);
        for z in 0..CHUNK_SIZE {
            for x in 0..CHUNK_SIZE {
                chunk.set(x, y, z, block);
            }
        }
    }
    chunk
}

/// A flat world of `radius` chunks each way: `(2 * radius + 1)^2` chunks, so
/// `radius = 0` is a single chunk and `radius = 1` is a 3x3.
pub fn flat_world(radius: i32) -> World {
    let mut world = World::new();
    for cz in -radius..=radius {
        for cx in -radius..=radius {
            world.insert(flat_chunk(ChunkPos::new(cx, cz)));
        }
    }
    world
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layers_are_the_flat_profile() {
        assert_eq!(flat_block(0), Block::BEDROCK);
        assert_eq!(flat_block(1), Block::STONE);
        assert_eq!(flat_block(2), Block::STONE);
        assert_eq!(flat_block(3), Block::DIRT);
        assert_eq!(flat_block(4), Block::DIRT);
        assert_eq!(flat_block(5), Block::GRASS);
        for y in FLAT_HEIGHT..256 {
            assert_eq!(flat_block(y), Block::AIR, "y {y}");
        }
    }

    #[test]
    fn a_flat_chunk_is_solid_only_in_its_first_section() {
        let c = flat_chunk(ChunkPos::new(2, -3));
        assert_eq!((c.x(), c.z()), (2, -3));
        assert_eq!(c.section_solid(0), 6 * 256);
        for s in 1..16 {
            assert!(c.section_is_empty(s), "section {s}");
        }
        assert_eq!(c.get(0, 0, 0), Block::BEDROCK);
        assert_eq!(c.get(15, 5, 15), Block::GRASS);
        assert!(c.get(0, 6, 0).is_air());
    }

    #[test]
    fn world_radius_is_in_chunks_per_side() {
        assert_eq!(flat_world(0).len(), 1);
        assert_eq!(flat_world(1).len(), 9);
        assert_eq!(flat_world(2).len(), 25);
    }
}
