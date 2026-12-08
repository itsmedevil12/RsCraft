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
use rscraft_world::CHUNK_HEIGHT;
use rscraft_world::world::{ChunkPos, World};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread::JoinHandle;

/// Light values are 0..=15; this is what a face outside every loaded chunk sees.
const UNLOADED_SKY: u8 = 15;

impl LightSource for LightEngine {
    fn light(&self, x: i32, y: i32, z: i32) -> (u8, u8) {
        // A face just outside the loaded world sees open sky, so the world does
        // not turn black at its border.
        if y < 0 || y >= CHUNK_HEIGHT as i32 || !self.has_chunk(ChunkPos::of(x, z)) {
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

/// What a worker hands back. A panic or a missing chunk still completes the
/// job, so the caller's pending count always drains and it can fall back to a
/// full relight instead of waiting forever.
#[derive(Debug)]
pub enum Baked {
    /// A chunk was lit.
    Chunk(BakedChunk),
    /// The job could not produce light (panic, or the chunk is gone).
    Failed(ChunkPos),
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
    results: Receiver<Baked>,
    next: usize,
    pending: usize,
}

impl LightingPool {
    /// Starts `threads` workers (at least one).
    ///
    /// Returns `Err` instead of panicking when a thread cannot be spawned, so a
    /// constrained device can fall back to main-thread lighting.
    pub fn new(threads: usize) -> Result<Self, String> {
        Self::new_with(threads, |world, cx, cz| {
            LightEngine::bake_chunk(world, cx, cz)
        })
    }

    /// [`Self::new`] with the per-chunk job injected, so a failing worker is
    /// testable without a real bad world.
    pub fn new_with<F>(threads: usize, job: F) -> Result<Self, String>
    where
        F: Fn(&World, i32, i32) -> Option<LightChunk> + Send + Sync + 'static,
    {
        let (result_tx, results) = channel();
        let job = Arc::new(job);
        let mut senders = Vec::new();
        let mut handles = Vec::new();
        for i in 0..threads.max(1) {
            let (job_tx, job_rx) = channel::<Job>();
            let result_tx = result_tx.clone();
            let job = Arc::clone(&job);
            let handle = std::thread::Builder::new()
                .name(format!("rscraft-light-{i}"))
                .spawn(move || {
                    while let Ok(item) = job_rx.recv() {
                        let pos = ChunkPos::new(item.cx, item.cz);
                        // A panic must still produce a result: otherwise the
                        // main thread's `pending` never reaches zero and edits
                        // pile up forever.
                        let baked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            job(&item.world, item.cx, item.cz)
                        }))
                        .ok()
                        .flatten();
                        let outcome = match baked {
                            Some(light) => Baked::Chunk(BakedChunk { pos, light }),
                            None => Baked::Failed(pos),
                        };
                        let _ = result_tx.send(outcome);
                    }
                });
            match handle {
                Ok(handle) => {
                    senders.push(job_tx);
                    handles.push(handle);
                }
                Err(e) => {
                    // Do not leave half a pool behind: stop what started and
                    // let the caller light the world on the main thread.
                    senders.clear();
                    for handle in handles.drain(..) {
                        let _ = handle.join();
                    }
                    return Err(format!("cannot start a light worker: {e}"));
                }
            }
        }
        Ok(Self {
            senders,
            handles,
            results,
            next: 0,
            pending: 0,
        })
    }

    /// A pool with no workers. [`Self::request`] is a no-op and `pending` stays
    /// zero, so the caller's fallback path runs immediately.
    pub fn empty() -> Self {
        let (_sender, results) = channel();
        Self {
            senders: Vec::new(),
            handles: Vec::new(),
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

    /// The next finished chunk (or failure), if one is ready. Never blocks.
    /// Both variants count as a completed job, so a failed worker cannot stall
    /// the caller.
    pub fn poll(&mut self) -> Option<Baked> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use rscraft_world::flat::flat_world;
    use std::time::{Duration, Instant};

    #[test]
    fn the_pool_bakes_every_chunk_and_matches_a_direct_bake() {
        let world = flat_world(1);
        let shared = snapshot(&world);
        let mut pool = LightingPool::new(2).expect("light workers");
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
                match baked {
                    Baked::Chunk(chunk) => got.push(chunk),
                    Baked::Failed(pos) => panic!("bake failed for {pos:?}"),
                }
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
            let direct =
                LightEngine::bake_chunk(&world, baked.pos.x, baked.pos.z).expect("chunk is loaded");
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

    #[test]
    fn a_panicking_worker_reports_failure_and_drains_pending() {
        let mut pool = LightingPool::new_with(1, |_, _, _| panic!("boom")).expect("worker");
        pool.request(Arc::new(World::new()), 0, 0);
        assert_eq!(pool.pending(), 1);

        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(outcome) = pool.poll() {
                assert!(matches!(outcome, Baked::Failed(_)));
                break;
            }
            assert!(Instant::now() < deadline, "the panic was never reported");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(pool.pending(), 0, "a failed job still completes");
    }

    #[test]
    fn an_empty_pool_is_idle_and_drops_requests() {
        let mut pool = LightingPool::empty();
        assert_eq!(pool.threads(), 0);
        pool.request(Arc::new(World::new()), 0, 0);
        assert_eq!(pool.pending(), 0);
        assert!(pool.poll().is_none());
    }
}
