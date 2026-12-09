//! Hashes generated blocks over a chunk grid, so an optimisation can be shown to
//! leave output bit-identical.
use rscraft_worldgen::generate::WorldGen;

fn main() {
    let generator = WorldGen::new(12345);
    let mut hash: u64 = 0xcbf29ce484222325;
    for cz in -4..4 {
        for cx in -4..4 {
            let chunk = generator.chunk_unchecked(cx, cz);
            for value in chunk.blocks() {
                hash ^= u64::from(value.raw());
                hash = hash.wrapping_mul(0x100000001b3);
            }
            for h in chunk.heights() {
                hash ^= u64::from(*h as u16);
                hash = hash.wrapping_mul(0x100000001b3);
            }
        }
    }
    println!("BLOCKS_HASH {hash:016x}");
}
