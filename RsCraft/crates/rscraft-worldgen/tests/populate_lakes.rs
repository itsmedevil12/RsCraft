//! Pins the draws the lake features take from the populate random.
//!
//! Values from `probe/PopulateLakes.java`. With `generate-structures=false` the five
//! structure passes are skipped without touching the random, so the lake draws are the
//! first thing after the seed derivation and can be compared directly.
//!
//! Note what this does and does not prove: the numbers are what vanilla produces for
//! these chunks, so any change to the seed or to the draw order shows up here. The
//! *shape* of the sequence (three draws for the water lake, two for the lava lake) is
//! taken from the bytecode, not from this test.

use rscraft_worldgen::random::JavaRandom;
use rscraft_worldgen::ravines_gen::populate_seed;

fn draws(chunk_x: i32, chunk_z: i32) -> (i32, i32, i32, i32, i32) {
    let mut random = JavaRandom::new(populate_seed(12345, chunk_x, chunk_z));
    let n1 = random.next_int_bound(16) + 8;
    let n2 = random.next_int_bound(256);
    let n3 = random.next_int_bound(16) + 8;
    let bound = random.next_int_bound(128) + 8;
    let n4 = random.next_int_bound(bound) + 8;
    let n5 = random.next_int_bound(16) + 8;
    (n1, n2, n3, n4, n5)
}

#[test]
fn the_lake_draws_match_vanilla() {
    assert_eq!(draws(0, 0), (13, 131, 22, 63, 8));
    assert_eq!(draws(-28, 9), (15, 111, 8, 22, 12));
    assert_eq!(draws(3, -7), (11, 1, 16, 12, 16));
}

#[test]
fn lake_positions_stay_inside_the_chunk() {
    // The first three draws are `nextInt(16) + 8`, so they land in 8..=23, and the
    // fourth is bounded by the draw above it. A sequence that forgot an offset, or that
    // drew from the wrong bound, breaks one of these.
    for (x, z) in [(0, 0), (-28, 9), (3, -7), (17, 23), (-100, 50)] {
        let (n1, n2, n3, n4, n5) = draws(x, z);
        assert!((8..=23).contains(&n1), "x offset {n1}");
        assert!((0..=255).contains(&n2), "height {n2}");
        assert!((8..=23).contains(&n3), "z offset {n3}");
        assert!((8..=143).contains(&n4), "lava height {n4}");
        assert!((8..=23).contains(&n5), "lava z offset {n5}");
    }
}
