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

use std::collections::{HashMap, VecDeque};

use rscraft_world::world::local;
use rscraft_world::{CHUNK_HEIGHT, CHUNK_SIZE, ChunkPos};

use crate::LightKind;
use crate::storage::LightChunk;
use crate::world::LightBlocks;

/// The six orthogonal neighbours, the only directions light moves.
const NEIGHBOURS: [(i32, i32, i32); 6] = [
    (0, -1, 0),
    (0, 1, 0),
    (-1, 0, 0),
    (1, 0, 0),
    (0, 0, -1),
    (0, 0, 1),
];

type Pos = (i32, i32, i32);
type Queue = VecDeque<Pos>;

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

    fn contains_y(self, y: i32) -> bool {
        (self.min_y..=self.max_y).contains(&y)
    }
}

/// Sky light and block light for every loaded chunk.
///
/// The engine is not generic: it owns only nibble arrays. Passing the world to
/// each call keeps the caller free to mutate its own world between calls.
#[derive(Default)]
pub struct LightEngine {
    chunks: HashMap<ChunkPos, LightChunk>,
}

impl LightEngine {
    pub fn new() -> Self {
        Self::default()
    }

    /// The light arrays of a chunk, if it is loaded in the engine.
    pub fn chunk(&self, pos: ChunkPos) -> Option<&LightChunk> {
        self.chunks.get(&pos)
    }

    /// Chunks currently taking part in the simulation, sorted.
    pub fn loaded_chunks(&self) -> Vec<ChunkPos> {
        let mut chunks: Vec<ChunkPos> = self.chunks.keys().copied().collect();
        chunks.sort();
        chunks
    }

    pub fn has_chunk(&self, pos: ChunkPos) -> bool {
        self.chunks.contains_key(&pos)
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
        let cp = ChunkPos::of(x, z);
        self.chunks
            .get(&cp)
            .map_or(0, |chunk| chunk.get(kind, local(x), y as usize, local(z)))
    }

    /// Light every chunk the world reports as loaded, from scratch.
    ///
    /// This is the reference implementation: it clears all stored light, seeds
    /// every column's sky and every emitter, then flood fills both kinds. Tests
    /// compare incremental updates against this.
    pub fn relight_all<W: LightBlocks>(&mut self, world: &W) {
        self.chunks.clear();
        let bounds = Bounds::of(world);
        let mut loaded = world.loaded_chunks();
        loaded.sort();
        loaded.dedup();
        for cp in &loaded {
            self.chunks.insert(*cp, LightChunk::new());
        }

        let mut sky = Queue::new();
        let mut block = Queue::new();
        for cp in &loaded {
            let base_x = cp.x * CHUNK_SIZE as i32;
            let base_z = cp.z * CHUNK_SIZE as i32;
            for lx in 0..CHUNK_SIZE as i32 {
                for lz in 0..CHUNK_SIZE as i32 {
                    let x = base_x + lx;
                    let z = base_z + lz;
                    self.seed_sky_column(world, x, z, bounds, &mut sky);
                    for y in bounds.min_y..=bounds.max_y {
                        if world.block(x, y, z).is_some_and(|id| id != 0) {
                            let emission = world.emission(x, y, z).min(15);
                            if emission > 0 {
                                self.set(LightKind::Block, x, y, z, emission);
                                block.push_back((x, y, z));
                            }
                        }
                    }
                }
            }
        }

        self.propagate_add(world, LightKind::Sky, &mut sky, bounds);
        self.propagate_add(world, LightKind::Block, &mut block, bounds);
    }

    /// Add one chunk to the simulation and light it, pulling light in from any
    /// neighbouring chunk that is already loaded.
    pub fn load_chunk<W: LightBlocks>(&mut self, world: &W, cx: i32, cz: i32) {
        let cp = ChunkPos::new(cx, cz);
        if self.chunks.contains_key(&cp) {
            // Re-loading a chunk that is already lit would leave stale light in
            // its neighbours; the safe path is a full relight.
            self.relight_all(world);
            return;
        }
        self.chunks.insert(cp, LightChunk::new());
        let bounds = Bounds::of(world);

        let mut sky = Queue::new();
        let mut block = Queue::new();
        let base_x = cx * CHUNK_SIZE as i32;
        let base_z = cz * CHUNK_SIZE as i32;
        for lx in 0..CHUNK_SIZE as i32 {
            for lz in 0..CHUNK_SIZE as i32 {
                let x = base_x + lx;
                let z = base_z + lz;
                self.seed_sky_column(world, x, z, bounds, &mut sky);
                for y in bounds.min_y..=bounds.max_y {
                    if world.block(x, y, z).is_some_and(|id| id != 0) {
                        let emission = world.emission(x, y, z).min(15);
                        if emission > 0 {
                            self.set(LightKind::Block, x, y, z, emission);
                            block.push_back((x, y, z));
                        }
                    }
                }
            }
        }
        self.seed_from_neighbours(cp, bounds, &mut sky, &mut block);

        self.propagate_add(world, LightKind::Sky, &mut sky, bounds);
        self.propagate_add(world, LightKind::Block, &mut block, bounds);
    }

    /// Drop a chunk. Removing a chunk can only make the neighbours darker, so
    /// the safe and still-cheap response is a full relight of what remains.
    pub fn unload_chunk<W: LightBlocks>(&mut self, world: &W, cx: i32, cz: i32) {
        self.chunks.remove(&ChunkPos::new(cx, cz));
        if !self.chunks.is_empty() {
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
        if !bounds.contains_y(y) || !self.chunks.contains_key(&ChunkPos::of(x, z)) {
            return;
        }
        self.update_block_light(world, x, y, z, bounds);
        self.update_sky_light(world, x, y, z, bounds);
    }

    // ---------------------------------------------------------------------
    // Seeding
    // ---------------------------------------------------------------------

    /// Write one column's direct sky light and queue every lit cell.
    ///
    /// The scan is `Chunk.generateSkylightMap`: start at 15 at the top, subtract
    /// the block's opacity, and subtract 1 from open air once the light is
    /// already below 15 (i.e. once an obstruction has been crossed).
    fn seed_sky_column<W: LightBlocks>(
        &mut self,
        world: &W,
        x: i32,
        z: i32,
        bounds: Bounds,
        queue: &mut Queue,
    ) {
        let mut level: i32 = 15;
        let mut y = bounds.max_y;
        while y >= bounds.min_y && level > 0 {
            let opacity = i32::from(world.opacity(x, y, z).min(15));
            let mut step = opacity;
            if step == 0 && level != 15 {
                step = 1;
            }
            level -= step;
            if level > 0 {
                let value = level as u8;
                if value > self.light(LightKind::Sky, x, y, z) {
                    self.set(LightKind::Sky, x, y, z, value);
                    queue.push_back((x, y, z));
                }
            }
            y -= 1;
        }
    }

    /// Push the border cells of loaded neighbouring chunks into the queues so
    /// light can flow into a newly loaded chunk.
    fn seed_from_neighbours(
        &self,
        cp: ChunkPos,
        bounds: Bounds,
        sky: &mut Queue,
        block: &mut Queue,
    ) {
        let base_x = cp.x * CHUNK_SIZE as i32;
        let base_z = cp.z * CHUNK_SIZE as i32;
        for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            let neighbour = ChunkPos::new(cp.x + dx, cp.z + dz);
            if !self.chunks.contains_key(&neighbour) {
                continue;
            }
            let (x0, x1) = if dx == -1 {
                (base_x - 1, base_x - 1)
            } else if dx == 1 {
                (base_x + CHUNK_SIZE as i32, base_x + CHUNK_SIZE as i32)
            } else {
                (base_x, base_x + CHUNK_SIZE as i32 - 1)
            };
            let (z0, z1) = if dz == -1 {
                (base_z - 1, base_z - 1)
            } else if dz == 1 {
                (base_z + CHUNK_SIZE as i32, base_z + CHUNK_SIZE as i32)
            } else {
                (base_z, base_z + CHUNK_SIZE as i32 - 1)
            };
            for x in x0..=x1 {
                for z in z0..=z1 {
                    for y in bounds.min_y..=bounds.max_y {
                        if self.light(LightKind::Sky, x, y, z) > 1 {
                            sky.push_back((x, y, z));
                        }
                        if self.light(LightKind::Block, x, y, z) > 1 {
                            block.push_back((x, y, z));
                        }
                    }
                }
            }
        }
    }

    // ---------------------------------------------------------------------
    // Flood fill
    // ---------------------------------------------------------------------

    /// Increase-only flood fill. Every queued cell already has its light; the
    /// cell pushes `level - attenuation` into neighbours that are darker.
    fn propagate_add<W: LightBlocks>(
        &mut self,
        world: &W,
        kind: LightKind,
        queue: &mut Queue,
        bounds: Bounds,
    ) {
        while let Some((x, y, z)) = queue.pop_front() {
            let level = self.light(kind, x, y, z);
            if level <= 1 {
                continue;
            }
            for (dx, dy, dz) in NEIGHBOURS {
                let (nx, ny, nz) = (x + dx, y + dy, z + dz);
                if !bounds.contains_y(ny) {
                    continue;
                }
                if !self.chunks.contains_key(&ChunkPos::of(nx, nz)) {
                    continue;
                }
                if world.block(nx, ny, nz).is_none() {
                    continue;
                }
                let attenuation = world.opacity(nx, ny, nz).clamp(1, 15);
                if level <= attenuation {
                    continue;
                }
                let target = level - attenuation;
                if target > self.light(kind, nx, ny, nz) {
                    self.set(kind, nx, ny, nz, target);
                    queue.push_back((nx, ny, nz));
                }
            }
        }
    }

    // ---------------------------------------------------------------------
    // Incremental updates
    // ---------------------------------------------------------------------

    /// Block light: remove the old contribution, then re-add the new emitter
    /// and every boundary of the hole.
    fn update_block_light<W: LightBlocks>(
        &mut self,
        world: &W,
        x: i32,
        y: i32,
        z: i32,
        bounds: Bounds,
    ) {
        let old_level = self.light(LightKind::Block, x, y, z);
        let new_emission = world.emission(x, y, z).min(15);
        self.set(LightKind::Block, x, y, z, 0);

        let mut remove: VecDeque<(i32, i32, i32, u8)> = VecDeque::new();
        let mut add = Queue::new();
        if old_level > 0 {
            remove.push_back((x, y, z, old_level));
        }

        while let Some((px, py, pz, level)) = remove.pop_front() {
            for (dx, dy, dz) in NEIGHBOURS {
                let (nx, ny, nz) = (px + dx, py + dy, pz + dz);
                if !bounds.contains_y(ny)
                    || !self.chunks.contains_key(&ChunkPos::of(nx, nz))
                    || world.block(nx, ny, nz).is_none()
                {
                    continue;
                }
                let neighbour_level = self.light(LightKind::Block, nx, ny, nz);
                if neighbour_level == 0 {
                    continue;
                }
                if neighbour_level < level {
                    // This cell was lit by the removed source.
                    self.set(LightKind::Block, nx, ny, nz, 0);
                    let emission = world.emission(nx, ny, nz).min(15);
                    if emission > 0 {
                        // It is its own source, so put it back.
                        self.set(LightKind::Block, nx, ny, nz, emission);
                        add.push_back((nx, ny, nz));
                    }
                    remove.push_back((nx, ny, nz, neighbour_level));
                } else {
                    // Brighter or equal: an independent boundary that can refill.
                    add.push_back((nx, ny, nz));
                }
            }
        }

        if new_emission > 0 {
            self.set(LightKind::Block, x, y, z, new_emission);
            add.push_back((x, y, z));
        }
        // The new block may be transparent, so neighbours can flow into it.
        for (dx, dy, dz) in NEIGHBOURS {
            let (nx, ny, nz) = (x + dx, y + dy, z + dz);
            if bounds.contains_y(ny) && self.light(LightKind::Block, nx, ny, nz) > 1 {
                add.push_back((nx, ny, nz));
            }
        }

        self.propagate_add(world, LightKind::Block, &mut add, bounds);
    }

    /// Sky light: the changed block can change the column's direct sunlight, so
    /// clear the column from the change downwards, remove what depended on it,
    /// re-seed the new direct values and every cleared cell's own sunlight, and
    /// flood fill back in.
    fn update_sky_light<W: LightBlocks>(
        &mut self,
        world: &W,
        x: i32,
        y: i32,
        z: i32,
        bounds: Bounds,
    ) {
        let mut direct_cache: HashMap<(i32, i32), Vec<u8>> = HashMap::new();
        let changed_direct = direct_sky_column(world, x, z, bounds);
        direct_cache.insert((x, z), changed_direct);

        let mut remove: VecDeque<(i32, i32, i32, u8)> = VecDeque::new();
        let mut add = Queue::new();

        // Everything at or below the change can be different; above it the
        // column's sunlight still comes from the open sky.
        for yy in bounds.min_y..=y {
            let old = self.light(LightKind::Sky, x, yy, z);
            if old > 0 {
                self.set(LightKind::Sky, x, yy, z, 0);
                remove.push_back((x, yy, z, old));
            }
        }

        while let Some((px, py, pz, level)) = remove.pop_front() {
            for (dx, dy, dz) in NEIGHBOURS {
                let (nx, ny, nz) = (px + dx, py + dy, pz + dz);
                if !bounds.contains_y(ny)
                    || !self.chunks.contains_key(&ChunkPos::of(nx, nz))
                    || world.block(nx, ny, nz).is_none()
                {
                    continue;
                }
                let neighbour_level = self.light(LightKind::Sky, nx, ny, nz);
                if neighbour_level == 0 {
                    continue;
                }
                if neighbour_level < level {
                    self.set(LightKind::Sky, nx, ny, nz, 0);
                    // Sky light is its own source in every column: restore the
                    // cell's direct sunlight, which is independent of the
                    // source that is being removed.
                    let direct = direct_cache
                        .entry((nx, nz))
                        .or_insert_with(|| direct_sky_column(world, nx, nz, bounds));
                    let own = direct[(ny - bounds.min_y) as usize];
                    if own > 0 {
                        self.set(LightKind::Sky, nx, ny, nz, own);
                        add.push_back((nx, ny, nz));
                    }
                    remove.push_back((nx, ny, nz, neighbour_level));
                } else {
                    add.push_back((nx, ny, nz));
                }
            }
        }

        // The new direct values for the changed column.
        for yy in bounds.min_y..=y {
            let i = (yy - bounds.min_y) as usize;
            let direct = direct_cache[&(x, z)][i];
            if direct > self.light(LightKind::Sky, x, yy, z) {
                self.set(LightKind::Sky, x, yy, z, direct);
                add.push_back((x, yy, z));
            }
        }
        // A broken block can open a dark cell to a lit neighbour.
        for (dx, dy, dz) in NEIGHBOURS {
            let (nx, ny, nz) = (x + dx, y + dy, z + dz);
            if bounds.contains_y(ny) && self.light(LightKind::Sky, nx, ny, nz) > 1 {
                add.push_back((nx, ny, nz));
            }
        }

        self.propagate_add(world, LightKind::Sky, &mut add, bounds);
    }

    // ---------------------------------------------------------------------
    // Storage
    // ---------------------------------------------------------------------

    /// Write light, ignoring positions outside the world or in a chunk the
    /// engine has not loaded.
    fn set(&mut self, kind: LightKind, x: i32, y: i32, z: i32, value: u8) -> bool {
        if !(0..CHUNK_HEIGHT as i32).contains(&y) {
            return false;
        }
        let cp = ChunkPos::of(x, z);
        match self.chunks.get_mut(&cp) {
            Some(chunk) => {
                chunk.set(kind, local(x), y as usize, local(z), value);
                true
            }
            None => false,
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

/// One column's direct sky light, top-down, for every Y in `bounds`.
fn direct_sky_column<W: LightBlocks>(world: &W, x: i32, z: i32, bounds: Bounds) -> Vec<u8> {
    let mut out = vec![0u8; (bounds.max_y - bounds.min_y + 1) as usize];
    let mut level: i32 = 15;
    let mut y = bounds.max_y;
    while y >= bounds.min_y && level > 0 {
        let opacity = i32::from(world.opacity(x, y, z).min(15));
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
