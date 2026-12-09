//! Throughput measurements, matching the windows `probe/Bench.java` uses on the
//! Java side so the two can be compared directly.
//!
//! ```text
//! cargo run -q --release -p rscraft-worldgen --example bench
//! ```
//!
//! Reported per chunk, because that is the unit a server actually generates.

use std::time::Instant;

use rscraft_worldgen::generate::WorldGen;
use rscraft_worldgen::layer::overworld;

const GRID_SIDE: i32 = 101; // 10201 chunks, same as the Java bench
const WARMUP: usize = 2;
const REPS: usize = 4;
const CHUNK_SIDE: i32 = 16; // 256 chunks
const CHUNK_WARMUP: usize = 1;
const CHUNK_REPS: usize = 3;

fn biome_pass(layer: &mut dyn rscraft_worldgen::layer::LayerSource) -> u128 {
    let origin = -(GRID_SIDE / 2);
    let mut sink: i64 = 0;
    let start = Instant::now();
    for cz in 0..GRID_SIDE {
        for cx in 0..GRID_SIDE {
            let values = layer.get_ints((origin + cx) * 16, (origin + cz) * 16, 16, 16);
            sink += i64::from(values[0]);
        }
    }
    let elapsed = start.elapsed().as_nanos();
    if sink == 42 {
        eprintln!(" ");
    }
    elapsed
}

fn chunk_pass() -> u128 {
    let origin = -(CHUNK_SIDE / 2);
    let generator = WorldGen::new(12345);
    let mut sink = 0usize;
    let start = Instant::now();
    for cz in 0..CHUNK_SIDE {
        for cx in 0..CHUNK_SIDE {
            let chunk = generator.chunk_unchecked(origin + cx, origin + cz);
            sink += chunk.solid_count();
        }
    }
    let elapsed = start.elapsed().as_nanos();
    if sink == 42 {
        eprintln!(" ");
    }
    elapsed
}

fn rss_mb() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            let kb: u64 = rest
                .split_whitespace()
                .next()
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
            return kb / 1024;
        }
    }
    0
}

fn main() {
    let biome_chunks = (GRID_SIDE * GRID_SIDE) as u128;

    // ---- biome layer stack -------------------------------------------------
    let mut layer = overworld(12345);
    let mut best = u128::MAX;
    for rep in 0..WARMUP + REPS {
        let elapsed = biome_pass(layer.as_mut());
        eprintln!("biome rep {rep} {}ms", elapsed / 1_000_000);
        if rep >= WARMUP {
            best = best.min(elapsed);
        }
    }
    println!("BIOME_CHUNKS {biome_chunks}");
    println!("BIOME_NS_PER_CHUNK {}", best / biome_chunks);
    println!(
        "BIOME_CHUNKS_PER_SEC {}",
        biome_chunks * 1_000_000_000 / best.max(1)
    );

    // ---- full chunks: terrain, caves, surface ------------------------------
    let chunks = (CHUNK_SIDE * CHUNK_SIDE) as u128;
    let mut best_chunk = u128::MAX;
    for rep in 0..CHUNK_WARMUP + CHUNK_REPS {
        let elapsed = chunk_pass();
        eprintln!("chunk rep {rep} {}ms", elapsed / 1_000_000);
        if rep >= CHUNK_WARMUP {
            best_chunk = best_chunk.min(elapsed);
        }
    }
    println!("TERRAIN_CHUNKS {chunks}");
    println!("TERRAIN_NS_PER_CHUNK {}", best_chunk / chunks);
    println!(
        "TERRAIN_CHUNKS_PER_SEC {}",
        chunks * 1_000_000_000 / best_chunk.max(1)
    );
    println!("TERRAIN_NS_PER_BLOCK {}", best_chunk / (chunks * 65536));
    println!("RSS_MB {}", rss_mb());
}
