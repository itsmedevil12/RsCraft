//! 4-bit light storage, one sky and one block nibble array per chunk.
//!
//! 1.8 stores light exactly this way: 16×256×16 blocks, 4 bits per block, so a
//! chunk carries `16 * 256 * 16 / 2 = 32,768` bytes per light type. The block
//! order is the chunk's own `(y << 8) | (z << 4) | x`, which makes a column and
//! a Y-layer contiguous.

use rscraft_world::{CHUNK_HEIGHT, CHUNK_SIZE};

use crate::LightKind;

/// Blocks in one chunk: 65,536.
pub const CHUNK_BLOCKS: usize = CHUNK_SIZE * CHUNK_HEIGHT * CHUNK_SIZE;

/// Bytes in one nibble array: 32,768.
pub const NIBBLE_BYTES: usize = CHUNK_BLOCKS / 2;

/// The flat index of a chunk-local block.
#[inline]
pub(crate) const fn index(x: usize, y: usize, z: usize) -> usize {
    (y << 8) | (z << 4) | x
}

#[inline]
fn get_nibble(buf: &[u8], i: usize) -> u8 {
    let byte = buf[i >> 1];
    if i & 1 == 0 { byte & 0x0F } else { byte >> 4 }
}

#[inline]
fn set_nibble(buf: &mut [u8], i: usize, value: u8) {
    let byte = &mut buf[i >> 1];
    if i & 1 == 0 {
        *byte = (*byte & 0xF0) | (value & 0x0F);
    } else {
        *byte = (*byte & 0x0F) | ((value & 0x0F) << 4);
    }
}

/// A chunk's sky and block light, packed as nibbles.
#[derive(Clone)]
pub struct LightChunk {
    sky: Box<[u8]>,
    block: Box<[u8]>,
}

impl Default for LightChunk {
    fn default() -> Self {
        Self::new()
    }
}

impl LightChunk {
    /// An all-dark chunk.
    pub fn new() -> Self {
        Self {
            sky: vec![0; NIBBLE_BYTES].into_boxed_slice(),
            block: vec![0; NIBBLE_BYTES].into_boxed_slice(),
        }
    }

    /// Light at chunk-local `(x, y, z)`, or 0 outside the chunk.
    pub fn get(&self, kind: LightKind, x: usize, y: usize, z: usize) -> u8 {
        if x >= CHUNK_SIZE || y >= CHUNK_HEIGHT || z >= CHUNK_SIZE {
            return 0;
        }
        get_nibble(self.buffer(kind), index(x, y, z))
    }

    /// Write light at chunk-local `(x, y, z)`; out-of-range writes are ignored.
    pub fn set(&mut self, kind: LightKind, x: usize, y: usize, z: usize, value: u8) {
        if x >= CHUNK_SIZE || y >= CHUNK_HEIGHT || z >= CHUNK_SIZE {
            return;
        }
        set_nibble(self.buffer_mut(kind), index(x, y, z), value);
    }

    /// Sky light at chunk-local `(x, y, z)`.
    pub fn sky(&self, x: usize, y: usize, z: usize) -> u8 {
        self.get(LightKind::Sky, x, y, z)
    }

    /// Block light at chunk-local `(x, y, z)`.
    pub fn block(&self, x: usize, y: usize, z: usize) -> u8 {
        self.get(LightKind::Block, x, y, z)
    }

    /// Light at a 1.8 chunk-local flat [`index`], without a coordinate check.
    #[inline]
    pub(crate) fn get_index(&self, kind: LightKind, i: usize) -> u8 {
        get_nibble(self.buffer(kind), i)
    }

    /// Write light at a 1.8 chunk-local flat [`index`].
    #[inline]
    pub(crate) fn set_index(&mut self, kind: LightKind, i: usize, value: u8) {
        set_nibble(self.buffer_mut(kind), i, value);
    }

    /// Fill one 16x16x16 section (2,048 nibble bytes) with one value.
    pub(crate) fn fill_section(&mut self, kind: LightKind, section: usize, value: u8) {
        const BYTES_PER_SECTION: usize = (16 * 16 * 16) / 2;
        let value = (value & 0x0F) | ((value & 0x0F) << 4);
        let start = section * BYTES_PER_SECTION;
        if start + BYTES_PER_SECTION <= NIBBLE_BYTES {
            self.buffer_mut(kind)[start..start + BYTES_PER_SECTION].fill(value);
        }
    }

    /// Fill a vertical range of one column with one value.
    pub(crate) fn fill_column_range(
        &mut self,
        kind: LightKind,
        x: usize,
        z: usize,
        y0: i32,
        y1: i32,
        value: u8,
    ) {
        if y0 > y1 || y0 < 0 || y1 >= CHUNK_HEIGHT as i32 {
            return;
        }
        let buf = self.buffer_mut(kind);
        for y in y0..=y1 {
            set_nibble(buf, index(x, y as usize, z), value);
        }
    }

    /// The raw sky nibble array, for a future renderer or a test fixture.
    pub fn sky_nibbles(&self) -> &[u8] {
        &self.sky
    }

    /// The raw block nibble array.
    pub fn block_nibbles(&self) -> &[u8] {
        &self.block
    }

    /// Set every value to 0.
    pub fn clear(&mut self) {
        self.sky.fill(0);
        self.block.fill(0);
    }

    fn buffer(&self, kind: LightKind) -> &[u8] {
        match kind {
            LightKind::Sky => &self.sky,
            LightKind::Block => &self.block,
        }
    }

    fn buffer_mut(&mut self, kind: LightKind) -> &mut [u8] {
        match kind {
            LightKind::Sky => &mut self.sky,
            LightKind::Block => &mut self.block,
        }
    }
}

impl std::fmt::Debug for LightChunk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LightChunk")
            .field("sky", &self.sky.len())
            .field("block", &self.block.len())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_value_round_trips_through_the_nibbles() {
        let mut chunk = LightChunk::new();
        for value in 0..=15u8 {
            chunk.set(LightKind::Sky, value as usize, value as usize, 7, value);
            chunk.set(LightKind::Block, 3, 200, value as usize, value);
        }
        for value in 0..=15u8 {
            assert_eq!(chunk.sky(value as usize, value as usize, 7), value);
            assert_eq!(chunk.block(3, 200, value as usize), value);
        }
    }

    #[test]
    fn adjacent_nibbles_do_not_disturb_each_other() {
        let mut chunk = LightChunk::new();
        chunk.set(LightKind::Sky, 0, 0, 0, 0x0A);
        chunk.set(LightKind::Sky, 1, 0, 0, 0x05);
        assert_eq!(chunk.sky(0, 0, 0), 0x0A);
        assert_eq!(chunk.sky(1, 0, 0), 0x05);
        // Overwrite one, the other survives.
        chunk.set(LightKind::Sky, 0, 0, 0, 0x0F);
        assert_eq!(chunk.sky(1, 0, 0), 0x05);
    }

    #[test]
    fn out_of_range_reads_are_dark_and_writes_are_ignored() {
        let mut chunk = LightChunk::new();
        assert_eq!(chunk.sky(16, 0, 0), 0);
        assert_eq!(chunk.sky(0, 256, 0), 0);
        chunk.set(LightKind::Sky, 16, 0, 0, 15);
        assert!(chunk.sky_nibbles().iter().all(|&b| b == 0));
        chunk.clear();
        assert!(chunk.sky_nibbles().iter().all(|&b| b == 0));
    }

    #[test]
    fn the_nibble_array_has_the_1_8_size() {
        assert_eq!(NIBBLE_BYTES, 32_768);
        assert_eq!(CHUNK_BLOCKS, 65_536);
    }
}
