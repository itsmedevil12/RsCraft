//! The property this crate exists to satisfy: after any place or break, the
//! incremental light field equals a full relight of the same world.
//!
//! The world is a deterministic 3×3 chunk region (with negative chunk
//! coordinates) containing terrain, caves, water, leaves and emitters. Edits are
//! a fixed pseudo-random script, including edits on chunk borders, so failures
//! are reproducible.

use rscraft_light::{LightEngine, SimpleWorld};

const AIR: u16 = 0;
const STONE: u16 = 1;
const GRASS: u16 = 2;
const WATER: u16 = 9;
const LEAVES: u16 = 18;
const GLOWSTONE: u16 = 89;

const MIN_Y: i32 = 0;
const MAX_Y: i32 = 127;

fn hash(x: i32, z: i32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (z as u32).wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2545_F491);
    h ^ (h >> 13)
}

fn next(state: &mut u64) -> u32 {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    (*state >> 33) as u32
}

/// 3×3 chunks at -1..=1, with ground, a cave pocket, ponds, leaves and lamps.
fn terrain() -> SimpleWorld {
    let mut world = SimpleWorld::new(MIN_Y, MAX_Y);
    for cx in -1..=1 {
        for cz in -1..=1 {
            world.add_chunk(cx, cz);
        }
    }

    for x in -16..32 {
        for z in -16..32 {
            let h = 32 + (hash(x, z) % 12) as i32;
            for y in 0..h {
                world.set_block(x, y, z, STONE, 0, 15, 0);
            }
            world.set_block(x, h, z, GRASS, 0, 15, 0);

            // A small cave pocket under some columns.
            if hash(x + 7, z - 3) % 17 == 0 {
                for y in (h / 2)..(h / 2 + 6) {
                    world.set_block(x, y, z, AIR, 0, 0, 0);
                }
            }
            // A pond on a coarse grid.
            if (x.div_euclid(4) + z.div_euclid(4)).rem_euclid(5) == 0 {
                world.set_block(x, h + 1, z, WATER, 0, 3, 0);
            }
            // A leaf canopy.
            if hash(x * 3, z * 5) % 11 == 0 {
                world.set_block(x, h + 3, z, LEAVES, 0, 1, 0);
            }
        }
    }

    // Emitters, including one on a chunk border and one at a negative chunk.
    for (x, y, z) in [
        (-5, 34, -4),
        (7, 30, 3),
        (20, 34, -9),
        (0, 30, 0),
        (15, 34, 15), // chunk 0 border
        (-1, 34, 8),  // chunk -1 / 0 border
    ] {
        world.set_block(x, y, z, GLOWSTONE, 0, 15, 15);
    }
    world
}

/// Assert every stored light value equals a full relight of `world`.
///
/// Comparing the nibble arrays per chunk covers all 65,536 positions of every
/// loaded chunk exactly, without a HashMap lookup per position.
fn assert_matches_full(incremental: &LightEngine, world: &SimpleWorld, context: &str) {
    let mut full = LightEngine::new();
    full.relight_all(world);

    let full_chunks = full.loaded_chunks();
    assert_eq!(
        incremental.loaded_chunks(),
        full_chunks,
        "{context}: chunk sets"
    );
    assert!(!full_chunks.is_empty(), "{context}: nothing was compared");

    for cp in full_chunks {
        let a = incremental.chunk(cp).expect("incremental chunk");
        let b = full.chunk(cp).expect("full chunk");
        assert_eq!(a.sky_nibbles(), b.sky_nibbles(), "{context}: sky in {cp:?}");
        assert_eq!(
            a.block_nibbles(),
            b.block_nibbles(),
            "{context}: block light in {cp:?}"
        );
    }
}

#[test]
fn incremental_matches_full_after_random_edits() {
    let mut world = terrain();
    let mut incremental = LightEngine::new();
    incremental.relight_all(&world);
    assert_matches_full(&incremental, &world, "initial");

    let mut rng = 0x0D15_EA5E_0000_0001u64;
    for step in 0..600u32 {
        let x = -16 + (next(&mut rng) % 48) as i32;
        let z = -16 + (next(&mut rng) % 48) as i32;
        let y = 5 + (next(&mut rng) % 60) as i32;
        let (id, opacity, emission) = match next(&mut rng) % 6 {
            0 => (AIR, 0, 0),
            1 => (STONE, 15, 0),
            2 => (WATER, 3, 0),
            3 => (LEAVES, 1, 0),
            4 => (GLOWSTONE, 15, 15),
            _ => (GRASS, 15, 0),
        };
        world.set_block(x, y, z, id, 0, opacity, emission);
        incremental.on_block_changed(&world, x, y, z);

        if step % 100 == 99 {
            assert_matches_full(&incremental, &world, &format!("after {step} edits"));
        }
    }
    assert_matches_full(&incremental, &world, "after all edits");
}

#[test]
fn breaking_a_shaft_into_a_cave_matches_full() {
    // A solid block with a dark pocket underneath, then a shaft from the top.
    let mut world = SimpleWorld::new(MIN_Y, MAX_Y);
    world.add_chunk(0, 0);
    for x in 0..16 {
        for z in 0..16 {
            for y in 0..40 {
                world.set_block(x, y, z, STONE, 0, 15, 0);
            }
        }
    }
    // A 5×5×5 cave at y 10..15.
    for x in 5..10 {
        for z in 5..10 {
            for y in 10..15 {
                world.set_block(x, y, z, AIR, 0, 0, 0);
            }
        }
    }

    let mut incremental = LightEngine::new();
    incremental.relight_all(&world);
    assert_eq!(incremental.sky(7, 12, 7), 0, "the cave starts dark");

    // Dig down to the cave one block at a time.
    for y in (15..=39).rev() {
        world.set_block(7, y, 7, AIR, 0, 0, 0);
        incremental.on_block_changed(&world, 7, y, 7);
    }
    assert!(incremental.sky(7, 15, 7) > 0, "the shaft lets sky in");
    assert_matches_full(&incremental, &world, "after the shaft");
}

#[test]
fn edits_on_a_chunk_border_stay_consistent() {
    let mut world = SimpleWorld::new(MIN_Y, MAX_Y);
    world.add_chunk(0, 0);
    world.add_chunk(1, 0);
    // A wall on the border, with a gap to open.
    for x in [15, 16] {
        for z in 0..16 {
            for y in 20..40 {
                world.set_block(x, y, z, STONE, 0, 15, 0);
            }
        }
    }
    world.set_block(15, 25, 8, GLOWSTONE, 0, 15, 15);

    let mut incremental = LightEngine::new();
    incremental.relight_all(&world);
    assert_matches_full(&incremental, &world, "initial border wall");

    // Open a hole straight through the border wall.
    for y in 28..34 {
        for x in [15, 16] {
            world.remove_block(x, y, 8);
            incremental.on_block_changed(&world, x, y, 8);
        }
    }
    // The light should now be visible on both sides of the seam.
    assert!(incremental.block_light(17, 30, 8) > 0);
    assert_matches_full(&incremental, &world, "after opening the seam");
}

#[test]
fn loading_chunks_one_by_one_matches_a_full_relight() {
    let world = terrain();
    let mut incremental = LightEngine::new();
    for cp in world.loaded_chunks() {
        incremental.load_chunk(&world, cp.x, cp.z);
    }
    assert_matches_full(&incremental, &world, "loaded one at a time");
}

#[test]
fn unloading_relights_what_remains() {
    let mut world = SimpleWorld::new(MIN_Y, MAX_Y);
    world.add_chunk(0, 0);
    world.add_chunk(1, 0);
    world.set_block(15, 30, 8, GLOWSTONE, 0, 15, 15);

    let mut engine = LightEngine::new();
    engine.relight_all(&world);
    assert!(engine.block_light(16, 30, 8) > 0);

    // Chunk 1 goes away. The world no longer reports it, and neither should
    // the engine.
    world = {
        let mut smaller = SimpleWorld::new(MIN_Y, MAX_Y);
        smaller.add_chunk(0, 0);
        smaller.set_block(15, 30, 8, GLOWSTONE, 0, 15, 15);
        smaller
    };
    engine.unload_chunk(&world, 1, 0);
    assert!(!engine.has_chunk(rscraft_world::ChunkPos::new(1, 0)));
    assert_eq!(engine.block_light(16, 30, 8), 0);
    assert_matches_full(&engine, &world, "after unload");
}

#[test]
fn editing_an_unloaded_chunk_is_a_no_op() {
    let mut world = SimpleWorld::new(MIN_Y, MAX_Y);
    world.add_chunk(0, 0);
    world.add_chunk(1, 0);
    let mut engine = LightEngine::new();
    // Only chunk 0 takes part in the simulation.
    engine.load_chunk(&world, 0, 0);
    world.set_block(20, 30, 8, GLOWSTONE, 0, 15, 15);
    engine.on_block_changed(&world, 20, 30, 8);
    assert!(!engine.has_chunk(rscraft_world::ChunkPos::new(1, 0)));
    assert_eq!(engine.block_light(20, 30, 8), 0);
}

#[test]
fn the_world_crate_adapter_works_with_the_engine() {
    use rscraft_world::{Block, Chunk, World};

    let mut world = World::new();
    let mut chunk = Chunk::new(0, 0);
    for x in 0..16 {
        for z in 0..16 {
            for y in 0..40 {
                chunk.set(x, y, z, Block::STONE);
            }
        }
    }
    // Glowstone id 89 at a known spot, so the adapter's emission table applies.
    chunk.set(8, 40, 8, Block::from_raw(89 << 4));
    world.insert(chunk);

    let mut engine = LightEngine::new();
    engine.relight_all(&world);
    assert_eq!(engine.sky(8, 60, 8), 15);
    assert_eq!(engine.sky(8, 20, 8), 0);
    assert_eq!(engine.block_light(8, 40, 8), 15);
    assert_eq!(engine.block_light(8, 41, 8), 14);

    // Break a hole in the roof, update incrementally, and compare.
    let mut incremental = LightEngine::new();
    incremental.relight_all(&world);
    {
        let chunk = world.chunk_mut(rscraft_world::ChunkPos::new(0, 0)).unwrap();
        chunk.set(3, 20, 3, Block::AIR);
    }
    incremental.on_block_changed(&world, 3, 20, 3);
    let mut full = LightEngine::new();
    full.relight_all(&world);
    for y in 0..128 {
        assert_eq!(incremental.sky(3, y, 3), full.sky(3, y, 3), "sky y={y}");
        assert_eq!(
            incremental.block_light(3, y, 3),
            full.block_light(3, y, 3),
            "block y={y}"
        );
    }
}

#[test]
fn chunks_can_be_baked_on_worker_threads() {
    let world = terrain();
    let mut full = LightEngine::new();
    full.relight_all(&world);

    let positions = world.loaded_chunks();
    let world = &world;
    let baked: Vec<(rscraft_world::ChunkPos, rscraft_light::LightChunk)> =
        std::thread::scope(|scope| {
            let handles: Vec<_> = positions
                .iter()
                .map(|&cp| {
                    scope.spawn(move || {
                        (
                            cp,
                            LightEngine::bake_chunk(world, cp.x, cp.z).expect("chunk is loaded"),
                        )
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|handle| handle.join().expect("worker panicked"))
                .collect()
        });

    assert_eq!(baked.len(), positions.len());
    for (cp, chunk) in baked {
        let expected = full.chunk(cp).expect("full relight has the chunk");
        assert_eq!(chunk.sky_nibbles(), expected.sky_nibbles(), "sky {cp:?}");
        assert_eq!(
            chunk.block_nibbles(),
            expected.block_nibbles(),
            "block light {cp:?}"
        );
    }
}

#[test]
fn installing_worker_baked_chunks_matches_a_full_relight() {
    let world = terrain();
    let mut positions = world.loaded_chunks();
    // Install out of order, and with neighbours still missing on one side, so
    // the seam reconciliation is exercised rather than a lucky fit.
    positions.sort_by_key(|cp| std::cmp::Reverse((cp.x, cp.z)));

    let mut installed = LightEngine::new();
    for cp in positions {
        let chunk = LightEngine::bake_chunk(&world, cp.x, cp.z).expect("chunk is loaded");
        installed.install_chunk(&world, cp, chunk);
    }

    assert_matches_full(&installed, &world, "installed");
}
