//! Pins the populate seed derivation against vanilla's.
//!
//! Values from `probe/PopulateSeed.java`, which mirrors the three lines at the top of
//! `ChunkProviderGenerate.func_73153_a`. Pinned because every decoration block in the
//! chunk depends on this one number: a wrong seed moves every tree, ore and flower.

use rscraft_worldgen::ravines_gen::populate_seed;

#[test]
fn the_populate_seed_matches_vanilla() {
    assert_eq!(populate_seed(12345, 0, 0), 12345);
    assert_eq!(populate_seed(12345, -28, 9), 4915215922288433628);
    assert_eq!(populate_seed(12345, 3, -7), -8218855382820530819);
    assert_eq!(populate_seed(12345, 1000, -1000), -3511798855483590919);
}

#[test]
fn neighbouring_chunks_get_different_seeds() {
    // The `/ 2 * 2 + 1` makes the multipliers odd, which is what decorrelates
    // neighbouring chunks; an even multiplier would repeat the pattern every other
    // chunk and this would fail.
    let a = populate_seed(12345, 0, 0);
    let b = populate_seed(12345, 1, 0);
    let c = populate_seed(12345, 0, 1);
    let d = populate_seed(12345, 1, 1);
    let all = [a, b, c, d];
    for i in 0..all.len() {
        for j in i + 1..all.len() {
            assert_ne!(all[i], all[j], "chunks {i} and {j} share a seed");
        }
    }
}
