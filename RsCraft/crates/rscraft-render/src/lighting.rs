//! Lighting on a small worker pool.
//!
//! `rscraft_light` can light one chunk on a worker thread with
//! [`LightEngine::bake_chunk`], but the engine itself is a main-thread value:
//! block edits must update it incrementally and in order. This module is the
//! bridge. It owns a fixed set of worker threads, each fed one chunk at a time
//! over a channel, and hands finished [`LightChunk`]s back to the caller, which
//! installs them into its own engine.
//!
//! Workers read a **snapshot** of the world, not the live one. The snapshot is
//! one `Arc<World>` shared by every job, so queueing a whole world costs one
//! clone; a block edit after the snapshot is handled incrementally, not by
//! re-baking. The app waits for the initial results and replays any edits made
//! during that window.

use crate::mesh::LightSource;
use rscraft_light::{LightChunk, LightEngine};
use rscraft_world::world::{ChunkPos, World};
use rscraft_world::{CHUNK_HEIGHT, CHUNK_SIZE};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread::JoinHandle;

/// Light values are 0..=15; this is what a face outside every loaded chunk sees.
const UNLOADED_SKY: u8 = 15;

impl LightSource for LightEngine {
    fn light(&self, x: i32, y: i32, z: i32) -> (u8, u8) {
        // A face just outside the loaded world sees open sky, so the world does
        // not turn black at its border.
        if y < 0 || y >= CHUNK_HEIGHT as i32 {
            return (UNLOADED_SKY, 0);
        }
        (self.sky(x, y, z), self.block_light(x, y, z))
    }
}

/// One finished chunk light.
#[derive(Debug)]
pub struct BakedChunk {
    pub pos: ChunkPos,
    pub light: LightChunk,
}

struct Job {
    world: Arc<World>,
    cx: i32,
    cz: i32,
}

/// A fixed pool of threads that bake chunk light.
pub struct LightingPool {
    senders: Vec<Sender<Job>>,
    handles: Vec<JoinHandle<()>>,
    results: Receiver<BakedChunk>,
    next: usize,
    pending: usize,
}

impl LightingPool {
    /// Starts `threads` workers (at least one).
    pub fn new(threads: usize) -> Self {
        let (result_tx, results) = channel();
        let mut senders = Vec::new();
        let mut handles = Vec::new();
        for i in 0..threads.max(1) {
            let (job_tx, job_rx) = channel::<Job>();
            let result_tx = result_tx.clone();
            let handle = std::thread::Builder::new()
                .name(format!("rscraft-light-{i}"))
                .spawn(move || {
                    while let Ok(job) = job_rx.recv() {
                        if let Some(light) =
                            LightEngine::bake_chunk(&*job.world, job.cx, job.cz)
                        {
                            let _ = result_tx.send(BakedChunk {
                                pos: ChunkPos::new(job.cx, job.cz),
                                light,
                            });
                        }
                    }
                })
                .expect("spawn a light worker");
            senders.push(job_tx);
            handles.push(handle);
        }
        Self {
            senders,
            handles,
            results,
            next: 0,
            pending: 0,
        }
    }

    /// Queues one chunk of `world` (the shared snapshot) for baking.
    pub fn request(&mut self, world: Arc<World>, cx: i32, cz: i32) {
        if self.senders.is_empty() {
            return;
        }
        let i = self.next % self.senders.len();
        self.next += 1;
        if self.senders[i].send(Job { world, cx, cz }).is_ok() {
            self.pending += 1;
        }
    }

    /// The next finished chunk, if one is ready. Never blocks.
    pub fn poll(&mut self) -> Option<BakedChunk> {
        match self.results.try_recv() {
            Ok(baked) => {
                self.pending = self.pending.saturating_sub(1);
                Some(baked)
            }
            Err(TryRecvError::Empty | TryRecvError::Disconnected) => None,
        }
    }

    /// Jobs queued but not yet handed back by [`Self::poll`].
    pub fn pending(&self) -> usize {
        self.pending
    }

    /// The worker count this pool was built with.
    pub fn threads(&self) -> usize {
        self.senders.len()
    }
}

impl Drop for LightingPool {
    fn drop(&mut self) {
        // Closing every job channel ends the workers' recv loops. Join so the
        // world snapshot's last `Arc` is dropped before the caller returns.
        self.senders.clear();
        for handle in self.handles.drain(..) {
            let _ = handle.join();
        }
    }
}

/// A cheap full copy of `world` for worker threads to read.
///
/// Chunks are cloned once; every job then shares the result through an `Arc`.
pub fn snapshot(world: &World) -> Arc<World> {
    let mut out = World::new();
    for chunk in world.chunks() {
        out.insert(chunk.clone());
    }
    Arc::new(out)
}

/// The chunks that can share a vertex or a light sample with `pos`:
/// `(2 * radius + 1)²` of them, in deterministic order.
pub fn neighbourhood(pos: ChunkPos, radius: i32) -> Vec<ChunkPos> {
    let mut out = Vec::with_capacity(((2 * radius + 1) * (2 * radius + 1)) as usize);
    for dz in -radius..=radius {
        for dx in -radius..=radius {
            out.push(ChunkPos::new(pos.x + dx, pos.z + dz));
        }
    }
    out
}

/// Chunks whose meshes can change when any block of `pos` changes.
///
/// Light from one edit travels at most 15 blocks, and a chunk is 16 wide, so it
/// cannot reach past the immediate 3×3 neighbourhood — including diagonals,
/// which `affected_chunks` deliberately leaves out for geometry.
pub fn light_neighbourhood(pos: ChunkPos) -> Vec<ChunkPos> {
    neighbourhood(pos, 1)
}

/// The world's horizontal size in chunks, for logs.
pub fn chunk_area(world: &World) -> usize {
    let _ = CHUNK_SIZE;
    world.chunks().count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rscraft_world::flat::flat_world;
    use std::time::{Duration, Instant};

    #[test]
    fn the_pool_bakes_every_chunk_and_matches_a_direct_bake() {
        let world = flat_world(1);
        let shared = snapshot(&world);
        let mut pool = LightingPool::new(2);
        assert_eq!(pool.threads(), 2);

        let mut wanted: Vec<ChunkPos> = world
            .chunks()
            .map(|c| ChunkPos::new(c.x(), c.z()))
            .collect();
        wanted.sort();
        for &pos in &wanted {
            pool.request(shared.clone(), pos.x, pos.z);
        }
        assert_eq!(pool.pending(), wanted.len());

        let mut got = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(20);
        while got.len() < wanted.len() {
            if let Some(baked) = pool.poll() {
                got.push(baked);
            } else if Instant::now() > deadline {
                panic!("pool stalled with {} of {} done", got.len(), wanted.len());
            } else {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        assert_eq!(pool.pending(), 0);
        got.sort_by_key(|b| (b.pos.x, b.pos.z));
        assert_eq!(got.len(), wanted.len());

        for baked in got {
            let direct = LightEngine::bake_chunk(&world, baked.pos.x, baked.pos.z)
                .expect("chunk is loaded");
            assert_eq!(
                baked.light.sky_nibbles(),
                direct.sky_nibbles(),
                "sky {:?}",
                baked.pos
            );
            assert_eq!(
                baked.light.block_nibbles(),
                direct.block_nibbles(),
                "block {:?}",
                baked.pos
            );
        }
    }

    #[test]
    fn a_neighbourhood_is_three_by_three_with_diagonals() {
        let n = light_neighbourhood(ChunkPos::new(4, -2));
        assert_eq!(n.len(), 9);
        assert!(n.contains(&ChunkPos::new(3, -3)));
        assert!(n.contains(&ChunkPos::new(5, -1)));
        assert!(n.contains(&ChunkPos::new(4, -2)));
    }
}
