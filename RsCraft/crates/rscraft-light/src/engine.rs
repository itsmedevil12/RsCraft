//! The light engine: 1.8.9 sky light and block light for a set of loaded
//! chunks, with an initial relight, incremental updates after a block change,
//! and flood fill that crosses chunk borders.
//!
//! The engine owns the light arrays and reads blocks through [`LightBlocks`],
//! so it never needs to know what a block is and the world never needs to know
//! that lighting exists.
//!
//! # 1.8 rules implemented here
//!
//! * A column's sky light starts at 15 at the top. While the column is open the
//!   light stays 15 all the way down; once it is below an obstruction, air
//!   costs 1 per block and a block costs its opacity. This is
//!   `Chunk.generateSkylightMap`.
//! * Block light is emitted by blocks (`emission`) and attenuates by
//!   `max(opacity, 1)` per orthogonal step, so air costs 1, water 3 and leaves 1.
//! * Light values are 0..=15 and live in nibble arrays, one per type per chunk.
//! * A block change removes the old contribution first (clearing cells that
//!   depended on it) and then re-adds from every remaining source, including
//!   the boundaries of the hole and the new block's own emission.
//! * Queues and storage use world coordinates, so a flood fill walks into the
//!   neighbouring chunk when it is loaded.
//!
//! # Performance
//!
//! The flood fill works on chunk-indexed arrays, not a map lookup per cell:
//! chunks live in a `Vec` and two chunks are addressed by index, with a single
//! `ChunkPos -> usize` lookup only when a queue entry crosses a border. Each
//! chunk caches its own opacity and emission bytes (built once per relight), so
//! the inner loop never calls back into the world. Columns report their highest
//! light-relevant block, which lets the relight fill whole empty sections above
//! the terrain with one `fill`, skip queueing cells that no neighbour can use,
//! and drop the empty part of the sky column scan. The queues are engine fields
//! and are cleared rather than reallocated.

use std::collections::{HashMap, HashSet};

use rscraft_world::world::local;
use rscraft_world::{CHUNK_HEIGHT, CHUNK_SIZE, ChunkPos};

use crate::LightKind;
use crate::storage::{CHUNK_BLOCKS, LightChunk, index as block_index};
use crate::world::LightBlocks;

#[derive(Clone, Copy, Debug)]
struct Bounds {
    min_y: i32,
    max_y: i32,
}

impl Bounds {
    fn of<W: LightBlocks>(world: &W) -> Self {
        Self {
            min_y: world.min_y().max(0),
            max_y: world.max_y().min(CHUNK_HEIGHT as i32 - 1),
        }
    }

    #[inline]
    fn contains_y(self, y: i32) -> bool {
        (self.min_y..=self.max_y).contains(&y)
    }
}

/// One flood-fill queue entry: a chunk index, a 1.8 local block index, and the
/// light level at the time it was queued.
#[derive(Clone, Copy, Debug)]
struct QItem {
    chunk: u32,
    index: u32,
    level: u8,
}

impl QItem {
    #[inline]
    fn new(chunk: usize, index: usize, level: u8) -> Self {
        Self {
            chunk: chunk as u32,
            index: index as u32,
            level,
        }
    }
}

/// A pending write into a neighbouring chunk, applied after the current chunk's
/// borrow is released.
#[derive(Clone, Copy, Debug)]
struct Cross {
    chunk: u32,
    index: u32,
    level: u8,
}

/// Per-chunk light plus the block data the flood fill needs, cached once.
struct ChunkData {
    pos: ChunkPos,
    light: LightChunk,
    /// Light opacity per 1.8 local index (0..=15).
    opacity: Box<[u8]>,
    /// Emission per 1.8 local index (0..=15).
    emission: Box<[u8]>,
    /// Highest light-relevant Y per column, or `min_y - 1`.
    column_top: [i16; 256],
    /// Highest light-relevant Y in the whole chunk.
    top_y: i32,
}

impl ChunkData {
    fn empty(pos: ChunkPos, bounds: Bounds) -> Self {
        Self {
            pos,
            light: LightChunk::new(),
            opacity: vec![0; CHUNK_BLOCKS].into_boxed_slice(),
            emission: vec![0; CHUNK_BLOCKS].into_boxed_slice(),
            column_top: [(bounds.min_y - 1) as i16; 256],
            top_y: bounds.min_y - 1,
        }
    }

    /// Read the blocks of one chunk into the cache.
    ///
    /// Only the Y range at or below each column's top can affect light, so the
    /// empty sections above the terrain are never read.
    fn load<W: LightBlocks>(world: &W, pos: ChunkPos, bounds: Bounds) -> Self {
        let mut data = Self::empty(pos, bounds);
        let base_x = pos.x * CHUNK_SIZE as i32;
        let base_z = pos.z * CHUNK_SIZE as i32;
        for lz in 0..CHUNK_SIZE {
            for lx in 0..CHUNK_SIZE {
                let x = base_x + lx as i32;
                let z = base_z + lz as i32;
                let Some(top) = world
                    .column_top(x, z)
                    .filter(|&top| top >= bounds.min_y && top <= bounds.max_y)
                else {
                    continue;
                };
                let col = (lz << 4) | lx;
                data.column_top[col] = top as i16;
                data.top_y = data.top_y.max(top);
                for y in bounds.min_y..=top {
                    let i = block_index(lx, y as usize, lz);
                    if let Some((_, opacity, emission)) = world.block_light(x, y, z) {
                        data.opacity[i] = opacity.min(15);
                        data.emission[i] = emission.min(15);
                    }
                }
            }
        }
        data
    }
}

/// Sky light and block light for every loaded chunk.
///
/// The engine is not generic: it owns only nibble arrays and the block cache.
/// Passing the world to each call keeps the caller free to mutate its own world
/// between calls.
#[derive(Default)]
pub struct LightEngine {
    chunks: Vec<ChunkData>,
    index: HashMap<ChunkPos, usize>,
    sky_queue: Vec<QItem>,
    block_queue: Vec<QItem>,
    remove_queue: Vec<QItem>,
    add_queue: Vec<QItem>,
    cross: Vec<Cross>,
}

impl LightEngine {
    pub fn new() -> Self {
        Self::default()
    }

    /// The light arrays of a chunk, if it is loaded in the engine.
    pub fn chunk(&self, pos: ChunkPos) -> Option<&LightChunk> {
        self.index.get(&pos).map(|&ci| &self.chunks[ci].light)
    }

    /// Chunks currently taking part in the simulation, sorted.
    pub fn loaded_chunks(&self) -> Vec<ChunkPos> {
        let mut chunks: Vec<ChunkPos> = self.chunks.iter().map(|chunk| chunk.pos).collect();
        chunks.sort();
        chunks
    }

    pub fn has_chunk(&self, pos: ChunkPos) -> bool {
        self.index.contains_key(&pos)
    }

    /// Sky light at world `(x, y, z)`, 0 outside the world or an unloaded chunk.
    pub fn sky(&self, x: i32, y: i32, z: i32) -> u8 {
        self.light(LightKind::Sky, x, y, z)
    }

    /// Block light at world `(x, y, z)`.
    pub fn block_light(&self, x: i32, y: i32, z: i32) -> u8 {
        self.light(LightKind::Block, x, y, z)
    }

    /// The light a renderer would use: the brighter of sky and block light.
    pub fn light_at(&self, x: i32, y: i32, z: i32) -> u8 {
        self.sky(x, y, z).max(self.block_light(x, y, z))
    }

    /// Light of one kind at world `(x, y, z)`.
    pub fn light(&self, kind: LightKind, x: i32, y: i32, z: i32) -> u8 {
        if !(0..CHUNK_HEIGHT as i32).contains(&y) {
            return 0;
        }
        match self.index.get(&ChunkPos::of(x, z)) {
            Some(&ci) => self.chunks[ci]
                .light
                .get_index(kind, block_index(local(x), y as usize, local(z))),
            None => 0,
        }
    }

    /// Light every chunk the world reports as loaded, from scratch.
    ///
    /// This is the reference implementation: it builds each chunk's block cache
    /// and sky column once, then flood fills both light kinds.
    pub fn relight_all<W: LightBlocks>(&mut self, world: &W) {
        let mut loaded = world.loaded_chunks();
        loaded.sort();
        loaded.dedup();
        self.relight_region(world, &loaded);
    }

    /// Relight exactly `positions` (restricted to chunks the world has loaded).
    ///
    /// Used by [`Self::relight_all`] and by [`Self::bake_chunk`], which lights a
    /// chunk together with the 3×3 halo that can reach it.
    pub fn relight_region<W: LightBlocks>(&mut self, world: &W, positions: &[ChunkPos]) {
        let bounds = Bounds::of(world);
        let loaded: HashSet<ChunkPos> = world.loaded_chunks().into_iter().collect();
        let mut wanted: Vec<ChunkPos> = positions
            .iter()
            .copied()
            .filter(|pos| loaded.contains(pos))
            .collect();
        wanted.sort();
        wanted.dedup();

        self.chunks.clear();
        self.index.clear();
        for pos in &wanted {
            let ci = self.chunks.len();
            self.index.insert(*pos, ci);
            self.chunks.push(ChunkData::load(world, *pos, bounds));
        }

        self.sky_queue.clear();
        self.block_queue.clear();
        let max_tops = Self::all_max_tops(&self.chunks, &self.index);
        for (ci, tops) in max_tops.iter().enumerate() {
            let data = &mut self.chunks[ci];
            Self::seed_sky(data, bounds, tops, &mut self.sky_queue, ci);
            Self::seed_block(data, bounds, &mut self.block_queue, ci);
        }

        Self::propagate(
            &mut self.chunks,
            &self.index,
            LightKind::Sky,
            &mut self.sky_queue,
            &mut self.cross,
            bounds,
        );
        Self::propagate(
            &mut self.chunks,
            &self.index,
            LightKind::Block,
            &mut self.block_queue,
            &mut self.cross,
            bounds,
        );
    }

    /// Add one chunk to the simulation and light it, pulling light in from any
    /// neighbouring chunk that is already loaded.
    pub fn load_chunk<W: LightBlocks>(&mut self, world: &W, cx: i32, cz: i32) {
        let pos = ChunkPos::new(cx, cz);
        if self.index.contains_key(&pos) {
            // Re-loading a chunk that is already lit would leave stale light in
            // its neighbours; the safe path is a full relight.
            self.relight_all(world);
            return;
        }
        let bounds = Bounds::of(world);
        let ci = self.chunks.len();
        self.chunks.push(ChunkData::load(world, pos, bounds));
        self.index.insert(pos, ci);

        let max_tops = Self::max_tops_for(&self.chunks, &self.index, ci);
        self.sky_queue.clear();
        self.block_queue.clear();
        {
            let data = &mut self.chunks[ci];
            Self::seed_sky(data, bounds, &max_tops, &mut self.sky_queue, ci);
            Self::seed_block(data, bounds, &mut self.block_queue, ci);
        }
        Self::seed_borders(
            &self.chunks,
            &self.index,
            ci,
            bounds,
            &mut self.sky_queue,
            &mut self.block_queue,
        );

        Self::propagate(
            &mut self.chunks,
            &self.index,
            LightKind::Sky,
            &mut self.sky_queue,
            &mut self.cross,
            bounds,
        );
        Self::propagate(
            &mut self.chunks,
            &self.index,
            LightKind::Block,
            &mut self.block_queue,
            &mut self.cross,
            bounds,
        );
    }

    /// Drop a chunk. Removing a chunk can only make the neighbours darker, so
    /// the safe and still-cheap response is a full relight of what remains.
    pub fn unload_chunk<W: LightBlocks>(&mut self, world: &W, cx: i32, cz: i32) {
        if self.index.remove(&ChunkPos::new(cx, cz)).is_some() {
            self.relight_all(world);
        }
    }

    /// Update lighting after the block at world `(x, y, z)` changed.
    ///
    /// Call this **after** the world has the new block. The engine reads the new
    /// block (opacity and emission) through the trait and uses the stored light
    /// to know what the old block contributed, so it does not need the old id.
    pub fn on_block_changed<W: LightBlocks>(&mut self, world: &W, x: i32, y: i32, z: i32) {
        let bounds = Bounds::of(world);
        if !bounds.contains_y(y) {
            return;
        }
        let Some(&ci) = self.index.get(&ChunkPos::of(x, z)) else {
            return;
        };
        let Some((_, opacity, emission)) = world.block_light(x, y, z) else {
            return;
        };
        let (lx, lz) = (local(x), local(z));
        let li = block_index(lx, y as usize, lz);
        {
            let data = &mut self.chunks[ci];
            data.opacity[li] = opacity.min(15);
            data.emission[li] = emission.min(15);
            Self::refresh_column_top(data, lx, lz, y, bounds);
        }

        Self::update_block_light(
            &mut self.chunks,
            &self.index,
            ci,
            li,
            bounds,
            &mut self.remove_queue,
            &mut self.add_queue,
            &mut self.cross,
        );
        Self::update_sky_light(
            &mut self.chunks,
            &self.index,
            ci,
            li,
            bounds,
            &mut self.remove_queue,
            &mut self.add_queue,
            &mut self.cross,
        );
    }

    /// Light a single chunk off the main thread.
    ///
    /// Builds a temporary engine over the chunk and its loaded 3×3 halo, which
    /// is enough for every source that can reach the chunk (light travels at
    /// most 15 blocks), and returns the centre `LightChunk`. The function only
    /// reads the world and has no shared state, so it is safe to call from a
    /// worker thread when the world is `Sync`.
    pub fn bake_chunk<W: LightBlocks + Sync>(world: &W, cx: i32, cz: i32) -> Option<LightChunk> {
        let centre = ChunkPos::new(cx, cz);
        let loaded: HashSet<ChunkPos> = world.loaded_chunks().into_iter().collect();
        if !loaded.contains(&centre) {
            return None;
        }
        let mut halo = Vec::with_capacity(9);
        for dz in -1..=1 {
            for dx in -1..=1 {
                let pos = ChunkPos::new(cx + dx, cz + dz);
                if loaded.contains(&pos) {
                    halo.push(pos);
                }
            }
        }
        let mut engine = LightEngine::new();
        engine.relight_region(world, &halo);
        engine.chunk(centre).cloned()
    }

    /// Install a chunk's light produced elsewhere, for example by
    /// [`Self::bake_chunk`] on a worker thread.
    ///
    /// The block cache is rebuilt from `world`, the supplied light replaces
    /// whatever was stored for `pos`, and the chunk's own border cells plus its
    /// neighbours' border cells are re-queued so the two sides reconcile across
    /// the seam. Intended for populating an engine with pre-baked chunks;
    /// replacing a chunk that is already lit can leave stale light beyond its
    /// neighbours, so use [`Self::relight_all`] for that.
    pub fn install_chunk<W: LightBlocks>(&mut self, world: &W, pos: ChunkPos, light: LightChunk) {
        let bounds = Bounds::of(world);
        let mut data = ChunkData::load(world, pos, bounds);
        data.light = light;
        let ci = match self.index.get(&pos) {
            Some(&ci) => {
                self.chunks[ci] = data;
                ci
            }
            None => {
                let ci = self.chunks.len();
                self.chunks.push(data);
                self.index.insert(pos, ci);
                ci
            }
        };

        self.sky_queue.clear();
        self.block_queue.clear();
        Self::seed_chunk_borders(
            &self.chunks,
            ci,
            bounds,
            &mut self.sky_queue,
            &mut self.block_queue,
        );
        Self::seed_borders(
            &self.chunks,
            &self.index,
            ci,
            bounds,
            &mut self.sky_queue,
            &mut self.block_queue,
        );

        Self::propagate(
            &mut self.chunks,
            &self.index,
            LightKind::Sky,
            &mut self.sky_queue,
            &mut self.cross,
            bounds,
        );
        Self::propagate(
            &mut self.chunks,
            &self.index,
            LightKind::Block,
            &mut self.block_queue,
            &mut self.cross,
            bounds,
        );
    }

    // ---------------------------------------------------------------------
    // Chunk cache and seeding
    // ---------------------------------------------------------------------

    /// Keep a column's top correct after the cached block data changed.
    fn refresh_column_top(data: &mut ChunkData, lx: usize, lz: usize, y: i32, bounds: Bounds) {
        let col = (lz << 4) | lx;
        // The caller already wrote the cache, so inspect the new values.
        let i = block_index(lx, y as usize, lz);
        let relevant = data.opacity[i] > 0 || data.emission[i] > 0;
        if relevant {
            if (y as i16) > data.column_top[col] {
                data.column_top[col] = y as i16;
            }
        } else if (y as i16) == data.column_top[col] {
            let mut ny = y - 1;
            while ny >= bounds.min_y {
                let i = block_index(lx, ny as usize, lz);
                if data.opacity[i] > 0 || data.emission[i] > 0 {
                    break;
                }
                ny -= 1;
            }
            data.column_top[col] = ny as i16;
        }
        data.top_y = data
            .column_top
            .iter()
            .copied()
            .max()
            .unwrap_or((bounds.min_y - 1) as i16) as i32;
    }

    fn all_max_tops(chunks: &[ChunkData], index: &HashMap<ChunkPos, usize>) -> Vec<[i16; 256]> {
        (0..chunks.len())
            .map(|ci| Self::max_tops_for(chunks, index, ci))
            .collect()
    }

    /// Per column, the highest relevant Y among this chunk and its four loaded
    /// horizontal neighbours. Queueing only up to this height is what keeps an
    /// open world from pushing every sky cell into the flood fill.
    fn max_tops_for(
        chunks: &[ChunkData],
        index: &HashMap<ChunkPos, usize>,
        ci: usize,
    ) -> [i16; 256] {
        let data = &chunks[ci];
        let pos = data.pos;
        let west = index.get(&ChunkPos::new(pos.x - 1, pos.z)).copied();
        let east = index.get(&ChunkPos::new(pos.x + 1, pos.z)).copied();
        let north = index.get(&ChunkPos::new(pos.x, pos.z - 1)).copied();
        let south = index.get(&ChunkPos::new(pos.x, pos.z + 1)).copied();
        let mut tops = data.column_top;
        for lz in 0..16 {
            for lx in 0..16 {
                let col = (lz << 4) | lx;
                let mut top = tops[col];
                // West / east: same chunk unless the column is on the border.
                if lx > 0 {
                    top = top.max(tops[col - 1]);
                } else if let Some(ci) = west {
                    top = top.max(chunks[ci].column_top[(lz << 4) | 15]);
                }
                if lx < 15 {
                    top = top.max(tops[col + 1]);
                } else if let Some(ci) = east {
                    top = top.max(chunks[ci].column_top[lz << 4]);
                }
                // North / south.
                if lz > 0 {
                    top = top.max(tops[col - 16]);
                } else if let Some(ci) = north {
                    top = top.max(chunks[ci].column_top[(15 << 4) | lx]);
                }
                if lz < 15 {
                    top = top.max(tops[col + 16]);
                } else if let Some(ci) = south {
                    top = top.max(chunks[ci].column_top[lx]);
                }
                tops[col] = top;
            }
        }
        tops
    }

    /// Write one chunk's direct sky light.
    ///
    /// Whole sections above the highest block in the chunk are filled with 15
    /// in one operation. Each column then fills the open part of its own top
    /// section, scans downward through the opacity cache, and queues only the
    /// cells a neighbour could actually use.
    fn seed_sky(
        data: &mut ChunkData,
        bounds: Bounds,
        max_nbr_top: &[i16; 256],
        queue: &mut Vec<QItem>,
        ci: usize,
    ) {
        let first_full = (((bounds.min_y + 15) / 16).max(0) as usize).min(16);
        // Bulk fill only sections strictly *above* the one containing the
        // highest block; that section still needs the per-column decay.
        let start = if data.top_y < bounds.min_y {
            first_full
        } else {
            ((data.top_y as usize) / 16 + 1).max(first_full).min(16)
        };
        for section in start..16 {
            data.light.fill_section(LightKind::Sky, section, 15);
        }
        let fill_end = ((start * 16) as i32 - 1).min(bounds.max_y);

        for lz in 0..16 {
            for lx in 0..16 {
                let col = (lz << 4) | lx;
                let top = data.column_top[col] as i32;
                let open_lo = (top + 1).max(bounds.min_y);
                if open_lo <= fill_end {
                    data.light
                        .fill_column_range(LightKind::Sky, lx, lz, open_lo, fill_end, 15);
                }
                let q_hi = (max_nbr_top[col] as i32 + 1).min(bounds.max_y);
                if open_lo <= q_hi {
                    for y in open_lo..=q_hi {
                        queue.push(QItem::new(ci, block_index(lx, y as usize, lz), 15));
                    }
                }
                if top >= bounds.min_y {
                    let max_q = max_nbr_top[col] as i32 + 1;
                    let mut level: i32 = 15;
                    let mut y = top;
                    while y >= bounds.min_y && level > 0 {
                        let i = block_index(lx, y as usize, lz);
                        let opacity = i32::from(data.opacity[i]);
                        let mut step = opacity;
                        if step == 0 && level != 15 {
                            step = 1;
                        }
                        level -= step;
                        if level > 0 {
                            data.light.set_index(LightKind::Sky, i, level as u8);
                            if level > 1 && y <= max_q {
                                queue.push(QItem::new(ci, i, level as u8));
                            }
                        }
                        y -= 1;
                    }
                }
            }
        }
    }

    /// Seed every emitter in a chunk.
    fn seed_block(data: &mut ChunkData, bounds: Bounds, queue: &mut Vec<QItem>, ci: usize) {
        let end = (((data.top_y + 1).max(bounds.min_y)) as usize)
            .min(CHUNK_HEIGHT)
            .saturating_mul(256);
        for i in 0..end {
            let emission = data.emission[i];
            if emission > 0 {
                data.light.set_index(LightKind::Block, i, emission);
                queue.push(QItem::new(ci, i, emission));
            }
        }
    }

    /// Push a chunk's own border cells into the queues, so its light flows out
    /// into neighbours after it is installed or replaced.
    fn seed_chunk_borders(
        chunks: &[ChunkData],
        ci: usize,
        bounds: Bounds,
        sky: &mut Vec<QItem>,
        block: &mut Vec<QItem>,
    ) {
        let data = &chunks[ci];
        for (lx0, lx1, lz0, lz1) in [
            (0, 15, 0, 0),
            (0, 15, 15, 15),
            (0, 0, 1, 14),
            (15, 15, 1, 14),
        ] {
            for lx in lx0..=lx1 {
                for lz in lz0..=lz1 {
                    for y in bounds.min_y..=bounds.max_y {
                        let i = block_index(lx, y as usize, lz);
                        let s = data.light.get_index(LightKind::Sky, i);
                        if s > 1 {
                            sky.push(QItem::new(ci, i, s));
                        }
                        let b = data.light.get_index(LightKind::Block, i);
                        if b > 1 {
                            block.push(QItem::new(ci, i, b));
                        }
                    }
                }
            }
        }
    }

    /// Push the border cells of the four loaded neighbours into the queues, so
    /// their light flows into a newly loaded chunk.
    fn seed_borders(
        chunks: &[ChunkData],
        index: &HashMap<ChunkPos, usize>,
        ci: usize,
        bounds: Bounds,
        sky: &mut Vec<QItem>,
        block: &mut Vec<QItem>,
    ) {
        let pos = chunks[ci].pos;
        for (dx, dz, lx0, lx1, lz0, lz1) in [
            (-1, 0, 15, 15, 0, 15),
            (1, 0, 0, 0, 0, 15),
            (0, -1, 0, 15, 15, 15),
            (0, 1, 0, 15, 0, 0),
        ] {
            let Some(&nci) = index.get(&ChunkPos::new(pos.x + dx, pos.z + dz)) else {
                continue;
            };
            let neighbour = &chunks[nci];
            for lx in lx0..=lx1 {
                for lz in lz0..=lz1 {
                    for y in bounds.min_y..=bounds.max_y {
                        let i = block_index(lx, y as usize, lz);
                        let s = neighbour.light.get_index(LightKind::Sky, i);
                        if s > 1 {
                            sky.push(QItem::new(nci, i, s));
                        }
                        let b = neighbour.light.get_index(LightKind::Block, i);
                        if b > 1 {
                            block.push(QItem::new(nci, i, b));
                        }
                    }
                }
            }
        }
    }

    // ---------------------------------------------------------------------
    // Flood fill
    // ---------------------------------------------------------------------

    /// Increase-only flood fill over chunk-indexed arrays.
    ///
    /// A queue item names its chunk, so the common case (the neighbour is in
    /// the same chunk) touches no map at all. Only a border crossing consults
    /// the chunk index, and those writes are deferred until the current chunk's
    /// mutable borrow ends.
    fn propagate(
        chunks: &mut [ChunkData],
        index: &HashMap<ChunkPos, usize>,
        kind: LightKind,
        queue: &mut Vec<QItem>,
        cross: &mut Vec<Cross>,
        bounds: Bounds,
    ) {
        let mut head = 0;
        while head < queue.len() {
            let item = queue[head];
            head += 1;
            let ci = item.chunk as usize;
            let li = item.index as usize;
            let level = chunks[ci].light.get_index(kind, li);
            if level <= 1 {
                continue;
            }
            cross.clear();
            {
                let data = &mut chunks[ci];
                let lx = (li & 15) as i32;
                let lz = ((li >> 4) & 15) as i32;
                let y = (li >> 8) as i32;
                if y > bounds.min_y {
                    Self::push_same(data, kind, li - 256, level, queue, ci);
                }
                if y < bounds.max_y {
                    Self::push_same(data, kind, li + 256, level, queue, ci);
                }
                if lx > 0 {
                    Self::push_same(data, kind, li - 1, level, queue, ci);
                } else {
                    Self::push_cross(data.pos, -1, 0, li + 15, level, index, cross);
                }
                if lx < 15 {
                    Self::push_same(data, kind, li + 1, level, queue, ci);
                } else {
                    Self::push_cross(data.pos, 1, 0, li - 15, level, index, cross);
                }
                if lz > 0 {
                    Self::push_same(data, kind, li - 16, level, queue, ci);
                } else {
                    Self::push_cross(data.pos, 0, -1, li + 240, level, index, cross);
                }
                if lz < 15 {
                    Self::push_same(data, kind, li + 16, level, queue, ci);
                } else {
                    Self::push_cross(data.pos, 0, 1, li - 240, level, index, cross);
                }
            }
            for c in cross.iter() {
                let nci = c.chunk as usize;
                let nli = c.index as usize;
                let data = &mut chunks[nci];
                let attenuation = data.opacity[nli].clamp(1, 15);
                if c.level <= attenuation {
                    continue;
                }
                let target = c.level - attenuation;
                if target > data.light.get_index(kind, nli) {
                    data.light.set_index(kind, nli, target);
                    queue.push(QItem::new(nci, nli, target));
                }
            }
        }
        queue.clear();
    }

    #[inline]
    fn push_same(
        data: &mut ChunkData,
        kind: LightKind,
        ni: usize,
        level: u8,
        queue: &mut Vec<QItem>,
        ci: usize,
    ) {
        let attenuation = data.opacity[ni].clamp(1, 15);
        if level <= attenuation {
            return;
        }
        let target = level - attenuation;
        if target > data.light.get_index(kind, ni) {
            data.light.set_index(kind, ni, target);
            queue.push(QItem::new(ci, ni, target));
        }
    }

    #[inline]
    fn push_cross(
        pos: ChunkPos,
        dx: i32,
        dz: i32,
        ni: usize,
        level: u8,
        index: &HashMap<ChunkPos, usize>,
        cross: &mut Vec<Cross>,
    ) {
        if let Some(&nci) = index.get(&ChunkPos::new(pos.x + dx, pos.z + dz)) {
            cross.push(Cross {
                chunk: nci as u32,
                index: ni as u32,
                level,
            });
        }
    }

    // ---------------------------------------------------------------------
    // Incremental updates
    // ---------------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    fn update_block_light(
        chunks: &mut [ChunkData],
        index: &HashMap<ChunkPos, usize>,
        ci: usize,
        li: usize,
        bounds: Bounds,
        remove: &mut Vec<QItem>,
        add: &mut Vec<QItem>,
        cross: &mut Vec<Cross>,
    ) {
        let old_level = chunks[ci].light.get_index(LightKind::Block, li);
        let new_emission = chunks[ci].emission[li];
        chunks[ci].light.set_index(LightKind::Block, li, 0);
        remove.clear();
        add.clear();
        if old_level > 0 {
            remove.push(QItem::new(ci, li, old_level));
        }

        let mut head = 0;
        while head < remove.len() {
            let item = remove[head];
            head += 1;
            let rci = item.chunk as usize;
            let rli = item.index as usize;
            cross.clear();
            {
                let data = &mut chunks[rci];
                let lx = (rli & 15) as i32;
                let lz = ((rli >> 4) & 15) as i32;
                let y = (rli >> 8) as i32;
                if y > bounds.min_y {
                    Self::remove_same_block(data, rli - 256, item.level, remove, add, rci);
                }
                if y < bounds.max_y {
                    Self::remove_same_block(data, rli + 256, item.level, remove, add, rci);
                }
                if lx > 0 {
                    Self::remove_same_block(data, rli - 1, item.level, remove, add, rci);
                } else {
                    Self::push_cross(data.pos, -1, 0, rli + 15, item.level, index, cross);
                }
                if lx < 15 {
                    Self::remove_same_block(data, rli + 1, item.level, remove, add, rci);
                } else {
                    Self::push_cross(data.pos, 1, 0, rli - 15, item.level, index, cross);
                }
                if lz > 0 {
                    Self::remove_same_block(data, rli - 16, item.level, remove, add, rci);
                } else {
                    Self::push_cross(data.pos, 0, -1, rli + 240, item.level, index, cross);
                }
                if lz < 15 {
                    Self::remove_same_block(data, rli + 16, item.level, remove, add, rci);
                } else {
                    Self::push_cross(data.pos, 0, 1, rli - 240, item.level, index, cross);
                }
            }
            for c in cross.iter() {
                let nci = c.chunk as usize;
                let nli = c.index as usize;
                let data = &mut chunks[nci];
                let nl = data.light.get_index(LightKind::Block, nli);
                if nl == 0 {
                    continue;
                }
                if nl < c.level {
                    data.light.set_index(LightKind::Block, nli, 0);
                    let emission = data.emission[nli];
                    if emission > 0 {
                        data.light.set_index(LightKind::Block, nli, emission);
                        add.push(QItem::new(nci, nli, emission));
                    }
                    remove.push(QItem::new(nci, nli, nl));
                } else {
                    add.push(QItem::new(nci, nli, nl));
                }
            }
        }

        if new_emission > 0 {
            chunks[ci]
                .light
                .set_index(LightKind::Block, li, new_emission);
            add.push(QItem::new(ci, li, new_emission));
        }
        Self::seed_cell_neighbours(chunks, index, ci, li, LightKind::Block, add, bounds);
        Self::propagate(chunks, index, LightKind::Block, add, cross, bounds);
    }

    #[inline]
    fn remove_same_block(
        data: &mut ChunkData,
        ni: usize,
        level: u8,
        remove: &mut Vec<QItem>,
        add: &mut Vec<QItem>,
        ci: usize,
    ) {
        let nl = data.light.get_index(LightKind::Block, ni);
        if nl == 0 {
            return;
        }
        if nl < level {
            data.light.set_index(LightKind::Block, ni, 0);
            let emission = data.emission[ni];
            if emission > 0 {
                data.light.set_index(LightKind::Block, ni, emission);
                add.push(QItem::new(ci, ni, emission));
            }
            remove.push(QItem::new(ci, ni, nl));
        } else {
            add.push(QItem::new(ci, ni, nl));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn update_sky_light(
        chunks: &mut [ChunkData],
        index: &HashMap<ChunkPos, usize>,
        ci: usize,
        li: usize,
        bounds: Bounds,
        remove: &mut Vec<QItem>,
        add: &mut Vec<QItem>,
        cross: &mut Vec<Cross>,
    ) {
        let (lx, lz) = (li & 15, (li >> 4) & 15);
        let x = chunks[ci].pos.x * CHUNK_SIZE as i32 + lx as i32;
        let z = chunks[ci].pos.z * CHUNK_SIZE as i32 + lz as i32;
        let y = (li >> 8) as i32;

        let mut direct_cache: HashMap<(i32, i32), Vec<u8>> = HashMap::new();
        direct_cache.insert((x, z), Self::direct_sky_column(chunks, index, x, z, bounds));

        remove.clear();
        add.clear();
        for yy in bounds.min_y..=y {
            let i = block_index(lx, yy as usize, lz);
            let old = chunks[ci].light.get_index(LightKind::Sky, i);
            if old > 0 {
                chunks[ci].light.set_index(LightKind::Sky, i, 0);
                remove.push(QItem::new(ci, i, old));
            }
        }

        let mut head = 0;
        while head < remove.len() {
            let item = remove[head];
            head += 1;
            let rci = item.chunk as usize;
            let rli = item.index as usize;
            let lx2 = (rli & 15) as i32;
            let lz2 = ((rli >> 4) & 15) as i32;
            let y2 = (rli >> 8) as i32;
            let pos = chunks[rci].pos;
            if y2 > bounds.min_y {
                Self::remove_neighbour_sky(
                    chunks,
                    index,
                    rci,
                    rli - 256,
                    item.level,
                    &mut direct_cache,
                    bounds,
                    remove,
                    add,
                );
            }
            if y2 < bounds.max_y {
                Self::remove_neighbour_sky(
                    chunks,
                    index,
                    rci,
                    rli + 256,
                    item.level,
                    &mut direct_cache,
                    bounds,
                    remove,
                    add,
                );
            }
            if lx2 > 0 {
                Self::remove_neighbour_sky(
                    chunks,
                    index,
                    rci,
                    rli - 1,
                    item.level,
                    &mut direct_cache,
                    bounds,
                    remove,
                    add,
                );
            } else if let Some(&nci) = index.get(&ChunkPos::new(pos.x - 1, pos.z)) {
                Self::remove_neighbour_sky(
                    chunks,
                    index,
                    nci,
                    rli + 15,
                    item.level,
                    &mut direct_cache,
                    bounds,
                    remove,
                    add,
                );
            }
            if lx2 < 15 {
                Self::remove_neighbour_sky(
                    chunks,
                    index,
                    rci,
                    rli + 1,
                    item.level,
                    &mut direct_cache,
                    bounds,
                    remove,
                    add,
                );
            } else if let Some(&nci) = index.get(&ChunkPos::new(pos.x + 1, pos.z)) {
                Self::remove_neighbour_sky(
                    chunks,
                    index,
                    nci,
                    rli - 15,
                    item.level,
                    &mut direct_cache,
                    bounds,
                    remove,
                    add,
                );
            }
            if lz2 > 0 {
                Self::remove_neighbour_sky(
                    chunks,
                    index,
                    rci,
                    rli - 16,
                    item.level,
                    &mut direct_cache,
                    bounds,
                    remove,
                    add,
                );
            } else if let Some(&nci) = index.get(&ChunkPos::new(pos.x, pos.z - 1)) {
                Self::remove_neighbour_sky(
                    chunks,
                    index,
                    nci,
                    rli + 240,
                    item.level,
                    &mut direct_cache,
                    bounds,
                    remove,
                    add,
                );
            }
            if lz2 < 15 {
                Self::remove_neighbour_sky(
                    chunks,
                    index,
                    rci,
                    rli + 16,
                    item.level,
                    &mut direct_cache,
                    bounds,
                    remove,
                    add,
                );
            } else if let Some(&nci) = index.get(&ChunkPos::new(pos.x, pos.z + 1)) {
                Self::remove_neighbour_sky(
                    chunks,
                    index,
                    nci,
                    rli - 240,
                    item.level,
                    &mut direct_cache,
                    bounds,
                    remove,
                    add,
                );
            }
        }

        let direct = direct_cache[&(x, z)].clone();
        for yy in bounds.min_y..=y {
            let i = block_index(lx, yy as usize, lz);
            let value = direct[(yy - bounds.min_y) as usize];
            if value > chunks[ci].light.get_index(LightKind::Sky, i) {
                chunks[ci].light.set_index(LightKind::Sky, i, value);
                add.push(QItem::new(ci, i, value));
            }
        }
        Self::seed_cell_neighbours(chunks, index, ci, li, LightKind::Sky, add, bounds);
        Self::propagate(chunks, index, LightKind::Sky, add, cross, bounds);
        remove.clear();
    }

    #[allow(clippy::too_many_arguments)]
    fn remove_neighbour_sky(
        chunks: &mut [ChunkData],
        index: &HashMap<ChunkPos, usize>,
        nci: usize,
        nli: usize,
        level: u8,
        direct_cache: &mut HashMap<(i32, i32), Vec<u8>>,
        bounds: Bounds,
        remove: &mut Vec<QItem>,
        add: &mut Vec<QItem>,
    ) {
        let nl = chunks[nci].light.get_index(LightKind::Sky, nli);
        if nl == 0 {
            return;
        }
        if nl < level {
            chunks[nci].light.set_index(LightKind::Sky, nli, 0);
            let (nx, nz) = Self::world_column(chunks, nci, nli);
            let own = {
                let direct = direct_cache
                    .entry((nx, nz))
                    .or_insert_with(|| Self::direct_sky_column(chunks, index, nx, nz, bounds));
                direct[((nli >> 8) as i32 - bounds.min_y) as usize]
            };
            if own > 0 {
                chunks[nci].light.set_index(LightKind::Sky, nli, own);
                add.push(QItem::new(nci, nli, own));
            }
            remove.push(QItem::new(nci, nli, nl));
        } else {
            add.push(QItem::new(nci, nli, nl));
        }
    }

    /// The world `(x, z)` column of a chunk-local index.
    #[inline]
    fn world_column(chunks: &[ChunkData], ci: usize, li: usize) -> (i32, i32) {
        let pos = chunks[ci].pos;
        (
            pos.x * CHUNK_SIZE as i32 + (li & 15) as i32,
            pos.z * CHUNK_SIZE as i32 + ((li >> 4) & 15) as i32,
        )
    }

    /// One column's direct sky light from the cached opacity, for every Y.
    fn direct_sky_column(
        chunks: &[ChunkData],
        index: &HashMap<ChunkPos, usize>,
        x: i32,
        z: i32,
        bounds: Bounds,
    ) -> Vec<u8> {
        let mut out = vec![0u8; (bounds.max_y - bounds.min_y + 1) as usize];
        let Some(&ci) = index.get(&ChunkPos::of(x, z)) else {
            return out;
        };
        let (lx, lz) = (local(x), local(z));
        let top = (chunks[ci].column_top[(lz << 4) | lx] as i32).min(bounds.max_y);
        let open_from = (top + 1).max(bounds.min_y);
        if open_from <= bounds.max_y {
            for y in open_from..=bounds.max_y {
                out[(y - bounds.min_y) as usize] = 15;
            }
        }
        let mut level: i32 = 15;
        let mut y = top;
        while y >= bounds.min_y && level > 0 {
            let i = block_index(lx, y as usize, lz);
            let opacity = i32::from(chunks[ci].opacity[i]);
            let mut step = opacity;
            if step == 0 && level != 15 {
                step = 1;
            }
            level -= step;
            if level > 0 {
                out[(y - bounds.min_y) as usize] = level as u8;
            }
            y -= 1;
        }
        out
    }

    /// Queue the six neighbours of a changed cell at their current light.
    fn seed_cell_neighbours(
        chunks: &[ChunkData],
        index: &HashMap<ChunkPos, usize>,
        ci: usize,
        li: usize,
        kind: LightKind,
        add: &mut Vec<QItem>,
        bounds: Bounds,
    ) {
        let lx = (li & 15) as i32;
        let lz = ((li >> 4) & 15) as i32;
        let y = (li >> 8) as i32;
        let pos = chunks[ci].pos;
        if y > bounds.min_y {
            Self::push_if_lit(chunks, ci, li - 256, kind, add);
        }
        if y < bounds.max_y {
            Self::push_if_lit(chunks, ci, li + 256, kind, add);
        }
        if lx > 0 {
            Self::push_if_lit(chunks, ci, li - 1, kind, add);
        } else if let Some(&nci) = index.get(&ChunkPos::new(pos.x - 1, pos.z)) {
            Self::push_if_lit(chunks, nci, li + 15, kind, add);
        }
        if lx < 15 {
            Self::push_if_lit(chunks, ci, li + 1, kind, add);
        } else if let Some(&nci) = index.get(&ChunkPos::new(pos.x + 1, pos.z)) {
            Self::push_if_lit(chunks, nci, li - 15, kind, add);
        }
        if lz > 0 {
            Self::push_if_lit(chunks, ci, li - 16, kind, add);
        } else if let Some(&nci) = index.get(&ChunkPos::new(pos.x, pos.z - 1)) {
            Self::push_if_lit(chunks, nci, li + 240, kind, add);
        }
        if lz < 15 {
            Self::push_if_lit(chunks, ci, li + 16, kind, add);
        } else if let Some(&nci) = index.get(&ChunkPos::new(pos.x, pos.z + 1)) {
            Self::push_if_lit(chunks, nci, li - 240, kind, add);
        }
    }

    #[inline]
    fn push_if_lit(
        chunks: &[ChunkData],
        ci: usize,
        li: usize,
        kind: LightKind,
        add: &mut Vec<QItem>,
    ) {
        let level = chunks[ci].light.get_index(kind, li);
        if level > 1 {
            add.push(QItem::new(ci, li, level));
        }
    }
}

impl std::fmt::Debug for LightEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LightEngine")
            .field("chunks", &self.chunks.len())
            .finish()
    }
}

#[cfg(test)]
mod send_sync {
    use super::LightEngine;
    use crate::storage::LightChunk;
    use crate::world::SimpleWorld;

    fn assert_send_sync<T: Send + Sync>() {}

    #[test]
    fn lighting_types_are_send_and_sync() {
        assert_send_sync::<LightEngine>();
        assert_send_sync::<LightChunk>();
        assert_send_sync::<SimpleWorld>();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::SimpleWorld;

    const STONE: u16 = 1;
    const WATER: u16 = 9;
    const LEAVES: u16 = 18;
    const GLOWSTONE: u16 = 89;

    fn flat_world() -> SimpleWorld {
        let mut world = SimpleWorld::new(0, 63);
        world.add_chunk(0, 0);
        world.fill_layer(0, STONE, 0, 15, 0);
        world
    }

    #[test]
    fn open_sky_is_15_and_solid_blocks_are_dark() {
        let world = flat_world();
        let mut engine = LightEngine::new();
        engine.relight_all(&world);
        assert_eq!(engine.sky(3, 63, 4), 15);
        assert_eq!(engine.sky(3, 0, 4), 0); // inside stone
        assert_eq!(engine.light_at(3, 0, 4), 0);
    }

    #[test]
    fn water_and_leaves_attenuate_by_their_1_8_opacity() {
        let mut world = SimpleWorld::new(0, 63);
        world.add_chunk(0, 0);
        // Whole layers: with open neighbours, light would flow in from the
        // side and hide the vertical attenuation.
        world.fill_layer(10, WATER, 0, 3, 0);
        world.fill_layer(11, LEAVES, 0, 1, 0);
        let mut engine = LightEngine::new();
        engine.relight_all(&world);
        // Open sky, then leaves (1), then water (3), then air (1 per block).
        let above = engine.sky(8, 12, 8);
        let leaves = engine.sky(8, 11, 8);
        let water = engine.sky(8, 10, 8);
        let below = engine.sky(8, 9, 8);
        assert_eq!(above, 15);
        assert_eq!(leaves, 14);
        assert_eq!(water, 11);
        assert_eq!(below, 10);
    }

    #[test]
    fn a_glowstone_lights_its_neighbourhood_and_fades_to_zero() {
        let mut world = SimpleWorld::new(0, 63);
        world.add_chunk(0, 0);
        world.set_block(8, 20, 8, GLOWSTONE, 0, 15, 15);
        let mut engine = LightEngine::new();
        engine.relight_all(&world);
        assert_eq!(engine.block_light(8, 20, 8), 15);
        assert_eq!(engine.block_light(8, 21, 8), 14);
        assert_eq!(engine.block_light(8, 22, 8), 13);
        assert_eq!(engine.block_light(8, 35, 8), 0);
        // Glowstone is opaque, so sky light above it is full and inside it 0.
        assert_eq!(engine.sky(8, 21, 8), 15);
        assert_eq!(engine.sky(8, 20, 8), 0);
    }

    #[test]
    fn light_crosses_a_chunk_border() {
        let mut world = SimpleWorld::new(0, 63);
        world.add_chunk(0, 0);
        world.add_chunk(1, 0);
        // Glowstone on the border column of chunk 0.
        world.set_block(15, 20, 8, GLOWSTONE, 0, 15, 15);
        let mut engine = LightEngine::new();
        engine.relight_all(&world);
        assert_eq!(engine.block_light(15, 20, 8), 15);
        assert_eq!(engine.block_light(16, 20, 8), 14); // in chunk 1
        assert_eq!(engine.block_light(17, 20, 8), 13);
    }

    #[test]
    fn incremental_matches_full_for_a_torch_added_and_removed() {
        let mut world = SimpleWorld::new(0, 63);
        world.add_chunk(0, 0);
        let mut engine = LightEngine::new();
        engine.relight_all(&world);

        world.set_block(4, 20, 4, GLOWSTONE, 0, 15, 15);
        engine.on_block_changed(&world, 4, 20, 4);
        let mut full = LightEngine::new();
        full.relight_all(&world);
        assert_eq!(engine.block_light(5, 20, 4), full.block_light(5, 20, 4));

        world.remove_block(4, 20, 4);
        engine.on_block_changed(&world, 4, 20, 4);
        full.relight_all(&world);
        assert_eq!(engine.block_light(4, 20, 4), 0);
        assert_eq!(engine.block_light(5, 20, 4), 0);
        assert_eq!(engine.block_light(5, 20, 4), full.block_light(5, 20, 4));
    }

    #[test]
    fn placing_a_block_in_an_open_column_darkens_it_and_breaking_restores() {
        let mut world = SimpleWorld::new(0, 63);
        world.add_chunk(0, 0);
        let mut engine = LightEngine::new();
        engine.relight_all(&world);
        let before = engine.sky(5, 30, 5);
        assert_eq!(before, 15);

        world.set_block(5, 40, 5, STONE, 0, 15, 0);
        engine.on_block_changed(&world, 5, 40, 5);
        assert_eq!(engine.sky(5, 40, 5), 0);
        // One block does not block the sides: the cell below gets 15 - 1.
        assert_eq!(engine.sky(5, 39, 5), 14);
        assert_eq!(engine.sky(5, 41, 5), 15);

        world.remove_block(5, 40, 5);
        engine.on_block_changed(&world, 5, 40, 5);
        assert_eq!(engine.sky(5, 40, 5), 15);
        assert_eq!(engine.sky(5, 30, 5), 15);

        let mut full = LightEngine::new();
        full.relight_all(&world);
        assert_eq!(engine.sky(5, 30, 5), full.sky(5, 30, 5));
    }

    #[test]
    fn loading_two_chunks_one_at_a_time_matches_a_full_relight() {
        let mut world = SimpleWorld::new(0, 63);
        world.add_chunk(0, 0);
        world.add_chunk(1, 0);
        world.fill_layer(0, STONE, 0, 15, 0);
        world.set_block(15, 20, 8, GLOWSTONE, 0, 15, 15);

        let mut incremental = LightEngine::new();
        incremental.load_chunk(&world, 0, 0);
        incremental.load_chunk(&world, 1, 0);

        let mut full = LightEngine::new();
        full.relight_all(&world);

        for cp in full.loaded_chunks() {
            for y in 0..64 {
                for lz in 0..16 {
                    for lx in 0..16 {
                        let x = cp.x * 16 + lx;
                        let z = cp.z * 16 + lz;
                        assert_eq!(
                            incremental.sky(x, y, z),
                            full.sky(x, y, z),
                            "sky at ({x}, {y}, {z})"
                        );
                        assert_eq!(
                            incremental.block_light(x, y, z),
                            full.block_light(x, y, z),
                            "block at ({x}, {y}, {z})"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn an_unloaded_chunk_is_dark_and_stops_propagation() {
        let mut world = SimpleWorld::new(0, 63);
        world.add_chunk(0, 0);
        world.set_block(15, 20, 8, GLOWSTONE, 0, 15, 15);
        let mut engine = LightEngine::new();
        engine.relight_all(&world);
        assert_eq!(engine.block_light(15, 20, 8), 15);
        assert_eq!(engine.block_light(16, 20, 8), 0); // chunk 1 not loaded
    }

    #[test]
    fn values_never_exceed_15() {
        let mut world = SimpleWorld::new(0, 63);
        world.add_chunk(0, 0);
        world.add_chunk(1, 0);
        world.set_block(3, 20, 3, GLOWSTONE, 0, 15, 15);
        world.set_block(20, 20, 3, GLOWSTONE, 0, 15, 15);
        let mut engine = LightEngine::new();
        engine.relight_all(&world);
        for cp in engine.loaded_chunks() {
            for y in 0..64 {
                for lz in 0..16 {
                    for lx in 0..16 {
                        let x = cp.x * 16 + lx;
                        let z = cp.z * 16 + lz;
                        assert!(engine.sky(x, y, z) <= 15);
                        assert!(engine.block_light(x, y, z) <= 15);
                    }
                }
            }
        }
    }
}
