//! Timing harness for `rscraft-light`.
//!
//! `cargo bench -p rscraft-light` (the workspace has no criterion dependency, so
//! this is a plain `harness = false` binary: it prints wall-clock numbers rather
//! than statistical estimates).
//!
//! Two measurements matter:
//!
//! * `relight_all` over a region: the reference cost, and what a chunk load
//!   effectively pays.
//! * `on_block_changed`: the cost of one place/break, including the sky-column
//!   rescan and the removal/addition flood fill.

use std::hint::black_box;
use std::time::{Duration, Instant};

use rscraft_light::{LightEngine, SimpleWorld};

const STONE: u16 = 1;
const GRASS: u16 = 2;
const WATER: u16 = 9;
const LEAVES: u16 = 18;
const GLOWSTONE: u16 = 89;

/// A small deterministic LCG, so the benchmark does not depend on rand.
fn next(state: &mut u64) -> u32 {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    (*state >> 33) as u32
}

fn height(x: i32, z: i32) -> i32 {
    48 + (x * 7 + z * 13).rem_euclid(11)
}

/// A `size × size` chunk region with terrain, water, leaves and a few lamps.
fn build_world(size: i32) -> SimpleWorld {
    let mut world = SimpleWorld::new(0, 127);
    for cx in 0..size {
        for cz in 0..size {
            world.add_chunk(cx, cz);
        }
    }
    for cx in 0..size {
        for cz in 0..size {
            for lx in 0..16 {
                for lz in 0..16 {
                    let x = cx * 16 + lx;
                    let z = cz * 16 + lz;
                    let h = height(x, z);
                    for y in 0..h {
                        world.set_block(x, y, z, STONE, 0, 15, 0);
                    }
                    world.set_block(x, h, z, GRASS, 0, 15, 0);
                    // A shallow pond in one corner of the region.
                    if (cx + cz) % 3 == 0 && (lx + lz) % 5 == 0 {
                        world.set_block(x, h + 1, z, WATER, 0, 3, 0);
                        world.set_block(x, h + 2, z, WATER, 0, 3, 0);
                    }
                    // A leaf canopy in another corner.
                    if (cx + cz) % 4 == 1 && (lx * lz) % 7 == 0 {
                        world.set_block(x, h + 3, z, LEAVES, 0, 1, 0);
                    }
                }
            }
            // One glowstone every two chunks, inside the stone.
            if (cx + cz) % 2 == 0 {
                let x = cx * 16 + 8;
                let z = cz * 16 + 8;
                world.set_block(x, height(x, z) + 2, z, GLOWSTONE, 0, 15, 15);
            }
        }
    }
    world
}

fn report(label: &str, total: Duration, runs: u32, work: &str) {
    let per = total / runs.max(1);
    println!("{label:<28} {per:>10.3?} / run   ({work}, {runs} runs, {total:.3?} total)");
}

fn main() {
    let size = 5;
    let mut world = build_world(size);
    let chunks = (size * size) as u32;

    let mut engine = LightEngine::new();
    engine.relight_all(&world); // warm up and allocate
    black_box(engine.light_at(8, 60, 8));

    // ----- full relight -------------------------------------------------
    let runs = 10;
    let start = Instant::now();
    for _ in 0..runs {
        engine.relight_all(black_box(&world));
    }
    let elapsed = start.elapsed();
    report(
        "relight_all",
        elapsed,
        runs,
        &format!("{chunks} chunks, 128 y"),
    );
    println!(
        "  {:.2} ms per chunk",
        (elapsed / runs).as_secs_f64() * 1000.0 / f64::from(chunks)
    );

    // ----- incremental place/break --------------------------------------
    let mut state = 0x1234_5678_9ABC_DEF0u64;
    let edits = 2_000u32;
    let start = Instant::now();
    for _ in 0..edits {
        let x = (next(&mut state) % (size as u32 * 16)) as i32;
        let z = (next(&mut state) % (size as u32 * 16)) as i32;
        let y = 10 + (next(&mut state) % 100) as i32;
        let (id, opacity, emission) = match next(&mut state) % 5 {
            0 => (0, 0, 0),           // air
            1 => (STONE, 15, 0),      // stone
            2 => (WATER, 3, 0),       // water
            3 => (LEAVES, 1, 0),      // leaves
            _ => (GLOWSTONE, 15, 15), // glowstone
        };
        world.set_block(x, y, z, id, 0, opacity, emission);
        engine.on_block_changed(&world, x, y, z);
        black_box(engine.light_at(x, y, z));
    }
    let elapsed = start.elapsed();
    report("on_block_changed", elapsed, edits, "random place/break");
    println!("  {:.1} edits/s", f64::from(edits) / elapsed.as_secs_f64());

    // ----- one roof hole, a common worst-ish case -----------------------
    let mut shaft_world = build_world(1);
    let mut shaft_engine = LightEngine::new();
    shaft_engine.relight_all(&shaft_world);
    let start = Instant::now();
    for _ in 0..100 {
        let h = height(8, 8);
        shaft_world.remove_block(8, h, 8); // break the grass, open the sky
        shaft_engine.on_block_changed(&shaft_world, 8, h, 8);
        shaft_world.set_block(8, h, 8, GRASS, 0, 15, 0);
        shaft_engine.on_block_changed(&shaft_world, 8, h, 8);
    }
    report(
        "break + replace grass",
        start.elapsed(),
        100,
        "opens a column to the sky",
    );
}
