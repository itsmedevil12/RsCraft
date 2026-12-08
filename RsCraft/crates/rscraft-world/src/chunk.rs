//! A 16x256x16 chunk: 65,536 blocks of `u16`, in 1.8's index order.
//!
//! The index is `(y << 8) | (z << 4) | x`, which is exactly what 1.8 uses for a
//! chunk's block array, so a column is contiguous in Y and a Y-layer is a
//! contiguous 256-block run. That keeps a vertical neighbour lookup one stride
//! apart and a horizontal one within one cache line.

use crate::block::Block;

pub const CHUNK_SIZE: usize = 16;
pub const CHUNK_HEIGHT: usize = 256;
/// 16³, the unit 1.8 subdivides a chunk into for lighting and meshing.
pub const SECTION_HEIGHT: usize = 16;
pub const CHUNK_SECTIONS: usize = CHUNK_HEIGHT / SECTION_HEIGHT;
pub const CHUNK_VOLUME: usize = CHUNK_SIZE * CHUNK_HEIGHT * CHUNK_SIZE;

/// The flat index of a chunk-local block. `x` and `z` must be < 16, `y` < 256.
#[inline]
pub const fn index(x: usize, y: usize, z: usize) -> usize {
    (y << 8) | (z << 4) | x
}

/// The chunk-local coordinates of a flat index.
#[inline]
pub const fn coords(i: usize) -> (usize, usize, usize) {
    (i & 15, i >> 8, (i >> 4) & 15)
}

#[derive(Clone)]
pub struct Chunk {
    x: i32,
    z: i32,
    blocks: Box<[Block; CHUNK_VOLUME]>,
    /// How many non-air blocks each 16³ section holds. The mesher skips a
    /// section whose count is zero, which is most of them.
    solid: [u16; CHUNK_SECTIONS],
}

impl Chunk {
    /// An all-air chunk at chunk coordinates `(x, z)`.
    pub fn new(x: i32, z: i32) -> Self {
        Self {
            x,
            z,
            blocks: Box::new([Block::AIR; CHUNK_VOLUME]),
            solid: [0; CHUNK_SECTIONS],
        }
    }

    pub fn x(&self) -> i32 {
        self.x
    }

    pub fn z(&self) -> i32 {
        self.z
    }

    /// Blocks in the section at `section` (a `y >> 4` value, 0..16).
    #[inline]
    pub fn section_solid(&self, section: usize) -> u16 {
        self.solid[section]
    }

    /// Whether section `section` holds no blocks at all.
    #[inline]
    pub fn section_is_empty(&self, section: usize) -> bool {
        self.solid[section] == 0
    }

    /// The block at chunk-local `(x, y, z)`. Panics outside the chunk.
    #[inline]
    pub fn get(&self, x: usize, y: usize, z: usize) -> Block {
        self.blocks[index(x, y, z)]
    }

    /// The block at chunk-local `(x, y, z)`, or air outside the chunk.
    #[inline]
    pub fn get_or_air(&self, x: i32, y: i32, z: i32) -> Block {
        let (x, y, z) = (x as usize, y as usize, z as usize);
        if x < CHUNK_SIZE && y < CHUNK_HEIGHT && z < CHUNK_SIZE {
            self.blocks[index(x, y, z)]
        } else {
            Block::AIR
        }
    }

    /// Places `block` at chunk-local `(x, y, z)`. Panics outside the chunk.
    pub fn set(&mut self, x: usize, y: usize, z: usize, block: Block) {
        let i = index(x, y, z);
        self.set_index(i, block);
    }

    /// Places `block` at a flat [`index`], keeping the per-section counts right.
    pub fn set_index(&mut self, i: usize, block: Block) {
        let previous = self.blocks[i];
        if previous.is_air() == block.is_air() {
            self.blocks[i] = block;
            return;
        }
        let section = (i >> 8) / SECTION_HEIGHT;
        if block.is_air() {
            self.solid[section] -= 1;
        } else {
            self.solid[section] += 1;
        }
        self.blocks[i] = block;
    }

    /// The whole block array, in [`index`] order.
    pub fn blocks(&self) -> &[Block; CHUNK_VOLUME] {
        &self.blocks
    }
}

impl std::fmt::Debug for Chunk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Chunk")
            .field("x", &self.x)
            .field("z", &self.z)
            .field("solid", &self.solid)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_order_is_y_then_z_then_x() {
        // (y << 8) | (z << 4) | x, the 1.8 layout.
        assert_eq!(index(0, 0, 0), 0);
        assert_eq!(index(1, 0, 0), 1);
        assert_eq!(index(0, 0, 1), 16);
        assert_eq!(index(0, 1, 0), 256);
        assert_eq!(index(15, 255, 15), 65_535);
        assert_eq!(index(15, 255, 15), CHUNK_VOLUME - 1);
    }

    #[test]
    fn coords_inverts_index() {
        for &(x, y, z) in &[(0, 0, 0), (15, 0, 15), (3, 128, 7), (15, 255, 15)] {
            assert_eq!(coords(index(x, y, z)), (x, y, z));
        }
        for i in [0usize, 1, 255, 256, 4095, 65_535] {
            let (x, y, z) = coords(i);
            assert_eq!(index(x, y, z), i);
        }
    }

    #[test]
    fn a_new_chunk_is_air() {
        let c = Chunk::new(-3, 7);
        assert_eq!((c.x(), c.z()), (-3, 7));
        assert!(c.blocks().iter().all(|b| b.is_air()));
        for s in 0..CHUNK_SECTIONS {
            assert!(c.section_is_empty(s));
        }
    }

    #[test]
    fn section_counts_track_set_and_clear() {
        let mut c = Chunk::new(0, 0);
        assert_eq!(c.section_solid(0), 0);
        c.set(3, 5, 9, Block::STONE);
        assert_eq!(c.section_solid(0), 1);
        assert_eq!(c.get(3, 5, 9), Block::STONE);
        c.set(3, 17, 9, Block::DIRT);
        assert_eq!(c.section_solid(1), 1);
        assert_eq!(c.section_solid(0), 1);
        // Overwriting stone with dirt is not a change in solidity.
        c.set(3, 5, 9, Block::DIRT);
        assert_eq!(c.section_solid(0), 1);
        c.set(3, 5, 9, Block::AIR);
        assert_eq!(c.section_solid(0), 0);
        assert!(c.section_is_empty(0));
    }

    #[test]
    fn get_or_air_is_air_outside() {
        let c = Chunk::new(0, 0);
        assert_eq!(c.get_or_air(0, 0, 0), Block::AIR);
        assert_eq!(c.get_or_air(-1, 0, 0), Block::AIR);
        assert_eq!(c.get_or_air(16, 0, 0), Block::AIR);
        assert_eq!(c.get_or_air(0, 256, 0), Block::AIR);
    }
}
