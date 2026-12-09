//! End-to-end pins for the assembled overworld chain.
//!
//! The expected values are the bytes a real 1.8.9 server stored in the chunk's
//! `Biomes` array, so this test fails if any layer, seed or zoom count changes.
//! Chunk (-13,-2) is included because it was the worst chunk during development.

use rscraft_worldgen::layer::overworld;

#[test]
fn overworld_matches_server_biomes() {
    let mut layer = overworld(12345);
    assert_eq!(
        layer.get_ints(-27 * 16, -4 * 16, 16, 1),
        vec![5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 19, 19, 19, 19]
    );
    assert_eq!(
        layer.get_ints(-13 * 16, -2 * 16, 16, 1),
        vec![133, 133, 133, 133, 133, 133, 133, 133, 133, 133, 133, 133, 133, 133, 133, 133]
    );
}
