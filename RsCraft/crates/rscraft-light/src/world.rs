//! The small trait the light engine works through, plus two worlds that
//! implement it: a dense in-memory [`SimpleWorld`] for tests and benchmarks,
//! and `rscraft_world::World` itself.
//!
//! The trait exists so the engine never needs to know what a block is. A world
//! says whether a chunk is loaded, what numeric block is at a position, how
//! much light that block absorbs, and how much it emits. Everything else is the
//! engine's business.

use std::collections::BTreeMap;

use rscraft_world::chunk::index;
use rscraft_world::world::local;
use rscraft_world::{CHUNK_HEIGHT, CHUNK_SECTIONS, CHUNK_SIZE, ChunkPos, World};

/// What the light engine needs to know about the world.
///
/// Coordinates are world coordinates, including negatives. A `block` of
/// `None` means "not loaded and not part of the simulation"; the engine treats
/// it like air for reading but never writes light there.
pub trait LightBlocks {
    /// The packed 1.8 block (`id << 4 | meta`), or `None` outside the world or
    /// in an unloaded chunk. Loaded air is `Some(0)`.
    fn block(&self, x: i32, y: i32, z: i32) -> Option<u16>;

    /// How much light the block absorbs: 0 for air and non-occluding blocks,
    /// up to 15 for a full opaque block. 1.8 uses water 3 and leaves 1.
    fn opacity(&self, x: i32, y: i32, z: i32) -> u8;

    /// Light the block emits, 0..=15 (torches, glowstone, lava, ...).
    fn emission(&self, x: i32, y: i32, z: i32) -> u8;

    /// Every chunk that should take part in the simulation.
    fn loaded_chunks(&self) -> Vec<ChunkPos>;

    /// Lowest block Y (inclusive).
    fn min_y(&self) -> i32 {
        0
    }

    /// Highest block Y (inclusive).
    fn max_y(&self) -> i32 {
        CHUNK_HEIGHT as i32 - 1
    }

    /// Block id, opacity and emission in one call.
    ///
    /// The engine's chunk cache calls this once per block; implementations
    /// should override it so the three values come from one lookup.
    fn block_light(&self, x: i32, y: i32, z: i32) -> Option<(u16, u8, u8)> {
        self.block(x, y, z).map(|id| {
            (
                id,
                self.opacity(x, y, z).min(15),
                self.emission(x, y, z).min(15),
            )
        })
    }

    /// The highest Y in this column that has a block affecting light
    /// (opacity > 0 or emission > 0), or `None` when the column has neither.
    ///
    /// The default scans downward. Implementations should override it so the
    /// engine can skip the empty sections above the terrain.
    fn column_top(&self, x: i32, z: i32) -> Option<i32> {
        let mut y = self.max_y();
        while y >= self.min_y() {
            if self.opacity(x, y, z) > 0 || self.emission(x, y, z) > 0 {
                return Some(y);
            }
            y -= 1;
        }
        None
    }
}

/// A dense, all-air world built chunk by chunk.
///
/// This is deliberately the simplest possible implementation: a `Vec<u16>` of
/// blocks and two `Vec<u8>`s per chunk. It exists for tests and the benchmark,
/// and as a worked example of implementing [`LightBlocks`].
pub struct SimpleWorld {
    chunks: BTreeMap<ChunkPos, SimpleChunk>,
    min_y: i32,
    max_y: i32,
}

#[derive(Clone, Debug)]
struct SimpleChunk {
    blocks: Vec<u16>,
    opacity: Vec<u8>,
    emission: Vec<u8>,
    /// Highest light-relevant Y per column, or `min_y - 1` when empty.
    column_top: Vec<i16>,
}

impl SimpleChunk {
    fn new(min_y: i32) -> Self {
        let volume = CHUNK_SIZE * CHUNK_HEIGHT * CHUNK_SIZE;
        Self {
            blocks: vec![0; volume],
            opacity: vec![0; volume],
            emission: vec![0; volume],
            column_top: vec![(min_y - 1) as i16; CHUNK_SIZE * CHUNK_SIZE],
        }
    }

    /// Keep the per-column top correct after a cell changed.
    fn update_top(&mut self, i: usize, lx: usize, lz: usize, y: i32, min_y: i32) {
        let col = (lz << 4) | lx;
        let relevant = self.opacity[i] > 0 || self.emission[i] > 0;
        if relevant {
            if (y as i16) > self.column_top[col] {
                self.column_top[col] = y as i16;
            }
        } else if (y as i16) == self.column_top[col] {
            let mut ny = y - 1;
            while ny >= min_y {
                let ni = index(lx, ny as usize, lz);
                if self.opacity[ni] > 0 || self.emission[ni] > 0 {
                    break;
                }
                ny -= 1;
            }
            self.column_top[col] = ny as i16;
        }
    }
}

impl SimpleWorld {
    /// A world with `min_y..=max_y` as its vertical extent. All coordinates
    /// inside a loaded chunk are valid at every one of those Y values.
    pub fn new(min_y: i32, max_y: i32) -> Self {
        assert!(
            0 <= min_y && min_y <= max_y && max_y < CHUNK_HEIGHT as i32,
            "vertical extent {min_y}..={max_y} is outside 0..{}",
            CHUNK_HEIGHT
        );
        Self {
            chunks: BTreeMap::new(),
            min_y,
            max_y,
        }
    }

    /// Add an all-air chunk.
    pub fn add_chunk(&mut self, cx: i32, cz: i32) -> &mut Self {
        self.chunks
            .insert(ChunkPos::new(cx, cz), SimpleChunk::new(self.min_y));
        self
    }

    /// Loaded chunks, sorted.
    pub fn loaded_chunks(&self) -> Vec<ChunkPos> {
        self.chunks.keys().copied().collect()
    }

    /// Put a block in a loaded chunk. `opacity` and `emission` are clamped to
    /// 0..=15.
    // Id, meta, opacity and emission are deliberately separate: tests spell out
    // the 1.8 block and its light properties rather than hiding them in a type.
    #[allow(clippy::too_many_arguments)]
    pub fn set_block(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        id: u16,
        meta: u8,
        opacity: u8,
        emission: u8,
    ) -> &mut Self {
        let i = self.slot(x, y, z);
        let (lx, lz) = (local(x), local(z));
        let min_y = self.min_y;
        let chunk = self
            .chunks
            .get_mut(&ChunkPos::of(x, z))
            .expect("set_block needs a loaded chunk");
        chunk.blocks[i] = (id << 4) | (u16::from(meta) & 0x0F);
        chunk.opacity[i] = opacity.min(15);
        chunk.emission[i] = emission.min(15);
        chunk.update_top(i, lx, lz, y, min_y);
        self
    }

    /// Turn a block into air.
    pub fn remove_block(&mut self, x: i32, y: i32, z: i32) -> &mut Self {
        self.set_block(x, y, z, 0, 0, 0, 0)
    }

    /// Change only the light opacity.
    pub fn set_opacity(&mut self, x: i32, y: i32, z: i32, opacity: u8) -> &mut Self {
        let i = self.slot(x, y, z);
        let (lx, lz) = (local(x), local(z));
        let min_y = self.min_y;
        let chunk = self
            .chunks
            .get_mut(&ChunkPos::of(x, z))
            .expect("set_opacity needs a loaded chunk");
        chunk.opacity[i] = opacity.min(15);
        chunk.update_top(i, lx, lz, y, min_y);
        self
    }

    /// Change only the emission.
    pub fn set_emission(&mut self, x: i32, y: i32, z: i32, emission: u8) -> &mut Self {
        let i = self.slot(x, y, z);
        let (lx, lz) = (local(x), local(z));
        let min_y = self.min_y;
        let chunk = self
            .chunks
            .get_mut(&ChunkPos::of(x, z))
            .expect("set_emission needs a loaded chunk");
        chunk.emission[i] = emission.min(15);
        chunk.update_top(i, lx, lz, y, min_y);
        self
    }

    /// Fill one Y layer of every loaded chunk with the same block.
    pub fn fill_layer(&mut self, y: i32, id: u16, meta: u8, opacity: u8, emission: u8) {
        let chunks: Vec<ChunkPos> = self.chunks.keys().copied().collect();
        for cp in chunks {
            for lx in 0..CHUNK_SIZE as i32 {
                for lz in 0..CHUNK_SIZE as i32 {
                    let x = cp.x * CHUNK_SIZE as i32 + lx;
                    let z = cp.z * CHUNK_SIZE as i32 + lz;
                    self.set_block(x, y, z, id, meta, opacity, emission);
                }
            }
        }
    }

    fn slot(&self, x: i32, y: i32, z: i32) -> usize {
        assert!(
            (self.min_y..=self.max_y).contains(&y),
            "y {y} is outside {}..={}",
            self.min_y,
            self.max_y
        );
        index(local(x), y as usize, local(z))
    }
}

impl LightBlocks for SimpleWorld {
    fn block(&self, x: i32, y: i32, z: i32) -> Option<u16> {
        if y < self.min_y || y > self.max_y {
            return None;
        }
        self.chunks
            .get(&ChunkPos::of(x, z))
            .map(|chunk| chunk.blocks[index(local(x), y as usize, local(z))])
    }

    fn opacity(&self, x: i32, y: i32, z: i32) -> u8 {
        if y < self.min_y || y > self.max_y {
            return 0;
        }
        self.chunks.get(&ChunkPos::of(x, z)).map_or(0, |chunk| {
            chunk.opacity[index(local(x), y as usize, local(z))]
        })
    }

    fn emission(&self, x: i32, y: i32, z: i32) -> u8 {
        if y < self.min_y || y > self.max_y {
            return 0;
        }
        self.chunks.get(&ChunkPos::of(x, z)).map_or(0, |chunk| {
            chunk.emission[index(local(x), y as usize, local(z))]
        })
    }

    fn block_light(&self, x: i32, y: i32, z: i32) -> Option<(u16, u8, u8)> {
        if y < self.min_y || y > self.max_y {
            return None;
        }
        let chunk = self.chunks.get(&ChunkPos::of(x, z))?;
        let i = index(local(x), y as usize, local(z));
        Some((chunk.blocks[i], chunk.opacity[i], chunk.emission[i]))
    }

    fn column_top(&self, x: i32, z: i32) -> Option<i32> {
        let chunk = self.chunks.get(&ChunkPos::of(x, z))?;
        let top = chunk.column_top[(local(z) << 4) | local(x)] as i32;
        (top >= self.min_y).then_some(top)
    }

    fn loaded_chunks(&self) -> Vec<ChunkPos> {
        self.chunks.keys().copied().collect()
    }

    fn min_y(&self) -> i32 {
        self.min_y
    }

    fn max_y(&self) -> i32 {
        self.max_y
    }
}

/// 1.8 light opacity by numeric id.
///
/// The default is 15 (a full opaque cube). Water is 3 and leaves are 1, as in
/// 1.8's `Block` overrides; the list of non-occluding ids is the 1.8 set of
/// blocks whose `isOpaqueCube` is false and that are not liquids.
fn opacity_of(id: u16) -> u8 {
    match id {
        0 => 0,
        8 | 9 => 3,    // flowing / still water
        18 | 161 => 1, // leaves, leaves2
        79 => 3,       // ice
        6 | 20 | 27 | 28 | 30 | 31 | 32 | 37 | 38 | 39 | 40 | 50 | 51 | 55 | 59 | 63 | 64 | 65
        | 66 | 68 | 69 | 70 | 71 | 72 | 75 | 76 | 77 | 78 | 83 | 90 | 93 | 94 | 96 | 101 | 102
        | 104 | 105 | 106 | 107 | 111 | 113 | 115 | 117 | 119 | 120 | 127 | 131 | 132 | 140
        | 141 | 142 | 143 | 144 | 145 | 146 | 147 | 148 | 149 | 150 | 151 | 154 | 157 | 167
        | 171 | 175 | 176 | 177 => 0,
        _ => 15,
    }
}

/// 1.8 block light emission by numeric id. Unlisted blocks emit nothing.
fn emission_of(id: u16) -> u8 {
    match id {
        10 | 11 => 15, // lava
        50 => 14,      // torch
        51 => 15,      // fire
        62 => 15,      // lit furnace
        74 => 9,       // lit redstone ore
        76 => 7,       // lit redstone torch
        89 => 15,      // glowstone
        91 => 15,      // lit pumpkin
        116 => 7,      // enchanting table
        117 => 1,      // brewing stand
        124 => 15,     // lit redstone lamp
        138 => 15,     // beacon
        169 => 15,     // sea lantern
        _ => 0,
    }
}

impl LightBlocks for World {
    fn block(&self, x: i32, y: i32, z: i32) -> Option<u16> {
        if y < 0 || y >= CHUNK_HEIGHT as i32 {
            return None;
        }
        // `World::get` returns air for an unloaded chunk; ask the chunk map
        // directly so "unloaded" is distinguishable from "loaded air".
        self.chunk(ChunkPos::of(x, z))
            .map(|_| self.get(x, y, z).raw())
    }

    fn opacity(&self, x: i32, y: i32, z: i32) -> u8 {
        if y < 0 || y >= CHUNK_HEIGHT as i32 {
            return 15;
        }
        self.chunk(ChunkPos::of(x, z))
            .map_or(0, |_| opacity_of(self.get(x, y, z).id()))
    }

    fn emission(&self, x: i32, y: i32, z: i32) -> u8 {
        if y < 0 || y >= CHUNK_HEIGHT as i32 {
            return 0;
        }
        self.chunk(ChunkPos::of(x, z))
            .map_or(0, |_| emission_of(self.get(x, y, z).id()))
    }

    fn loaded_chunks(&self) -> Vec<ChunkPos> {
        self.chunks()
            .map(|chunk| ChunkPos::new(chunk.x(), chunk.z()))
            .collect()
    }

    fn block_light(&self, x: i32, y: i32, z: i32) -> Option<(u16, u8, u8)> {
        if y < 0 || y >= CHUNK_HEIGHT as i32 {
            return None;
        }
        let chunk = self.chunk(ChunkPos::of(x, z))?;
        let block = chunk.get(local(x), y as usize, local(z));
        let id = block.id();
        Some((block.raw(), opacity_of(id), emission_of(id)))
    }

    fn column_top(&self, x: i32, z: i32) -> Option<i32> {
        let chunk = self.chunk(ChunkPos::of(x, z))?;
        let (lx, lz) = (local(x), local(z));
        // Sections are the unit of emptiness: skip whole 16^3 sections that
        // hold no blocks at all, then scan the top occupied one.
        for section in (0..CHUNK_SECTIONS).rev() {
            if chunk.section_is_empty(section) {
                continue;
            }
            let start = section * 16;
            for y in (start..start + 16).rev() {
                let id = chunk.get(lx, y, lz).id();
                if opacity_of(id) > 0 || emission_of(id) > 0 {
                    return Some(y as i32);
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simple_world_reads_back_what_was_written() {
        let mut world = SimpleWorld::new(0, 63);
        world.add_chunk(0, 0);
        world.set_block(1, 2, 3, 7, 2, 15, 3);
        assert_eq!(world.block(1, 2, 3), Some((7 << 4) | 2));
        assert_eq!(world.opacity(1, 2, 3), 15);
        assert_eq!(world.emission(1, 2, 3), 3);
        // Unloaded chunk and outside vertical bounds.
        assert_eq!(world.block(100, 2, 3), None);
        assert_eq!(world.block(1, 64, 3), None);
    }

    #[test]
    fn the_1_8_opacity_table_matches_the_documented_values() {
        assert_eq!(opacity_of(0), 0); // air
        assert_eq!(opacity_of(8), 3); // water
        assert_eq!(opacity_of(9), 3);
        assert_eq!(opacity_of(18), 1); // leaves
        assert_eq!(opacity_of(1), 15); // stone
        assert_eq!(opacity_of(2), 15); // grass
        assert_eq!(opacity_of(7), 15); // bedrock
    }

    #[test]
    fn the_1_8_emission_table_matches_the_documented_values() {
        assert_eq!(emission_of(89), 15); // glowstone
        assert_eq!(emission_of(50), 14); // torch
        assert_eq!(emission_of(10), 15); // lava
        assert_eq!(emission_of(1), 0); // stone
    }

    #[test]
    fn the_real_world_adapter_sees_loaded_air_as_some() {
        let mut world = World::new();
        world.insert(rscraft_world::Chunk::new(0, 0));
        assert_eq!(world.block(0, 64, 0), Some(0));
        assert_eq!(world.block(16, 64, 0), None); // chunk 1 not loaded
        assert_eq!(world.block(0, 256, 0), None);
    }
}
