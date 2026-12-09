//! Pins the exact bytes chunk generation produces.
//!
//! Optimisation work must not change output. If a change to the noise, the surface
//! builder, the caves or the biome sampling alters a single block, this fails and
//! names the hash. Regenerate the constant only when a change is meant to change
//! the world.

use rscraft_worldgen::generate::WorldGen;

fn hash_grid(generator: &WorldGen) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for cz in -4..4 {
        for cx in -4..4 {
            let chunk = generator.chunk_unchecked(cx, cz);
            for block in chunk.blocks() {
                hash ^= u64::from(block.raw());
                hash = hash.wrapping_mul(0x100000001b3);
            }
            for height in chunk.heights() {
                hash ^= u64::from(*height as u16);
                hash = hash.wrapping_mul(0x100000001b3);
            }
        }
    }
    hash
}

#[test]
fn chunk_output_is_unchanged() {
    let generator = WorldGen::new(12345);
    let hash = hash_grid(&generator);
    assert_eq!(
        hash, 0x77d4fa870e71e685,
        "chunk output changed: {hash:016x}. If that was intentional, update the constant."
    );
}

#[test]
fn chunk_output_is_deterministic() {
    let generator = WorldGen::new(12345);
    assert_eq!(hash_grid(&generator), hash_grid(&generator));
}
