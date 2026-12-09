//! Bedrock and the surface layers: `BiomeGenBase.func_180628_b`.
//!
//! This runs after the density pass and before the caves, once per column, using the
//! chunk's shared random in a fixed order: one `nextDouble` per column for the depth,
//! then one `nextInt(5)` per y, then an occasional `nextInt(4)` where a sand filler
//! runs out. Getting that order wrong shifts every later column in the chunk, so the
//! order is the contract this module is written against.
//!
//! The perlin that sets the depth is [`crate::simplex::Perlin`], verified value for
//! value against vanilla before this module was written.

use crate::blocks::{
    ID_AIR, ID_BEDROCK, ID_GRAVEL, ID_ICE, ID_SAND, ID_SANDSTONE, ID_STONE, ID_WATER,
};
use crate::random::JavaRandom;
use rscraft_world::block::Block;

/// `Blocks.field_150391_bh`, which the surface tables also need.
const ID_MYCELIUM: u16 = 110;

/// The top block of each biome, from `probe/SurfaceTables.java`.
const TOP: &[(u16, u16)] = &[
    (0, 2), (1, 2), (2, 12), (3, 2), (4, 2), (5, 2), (6, 2), (7, 2), (8, 2), (9, 3), (10, 2),
    (11, 2), (12, 2), (13, 2), (14, 110), (15, 110), (16, 12), (17, 12), (18, 2), (19, 2),
    (20, 2), (21, 2), (22, 2), (23, 2), (24, 2), (25, 1), (26, 12), (27, 2), (28, 2), (29, 2),
    (30, 2), (31, 2), (32, 2), (33, 2), (34, 2), (35, 2), (36, 2), (37, 12), (38, 12), (39, 12),
    (129, 2), (130, 12), (131, 2), (132, 2), (133, 2), (134, 2), (140, 80), (149, 2), (151, 2),
    (155, 2), (156, 2), (157, 2), (158, 2), (160, 2), (161, 2), (162, 2), (163, 2), (164, 2),
    (165, 12), (166, 12), (167, 12),
];

/// The filler block of each biome.
const FILLER: &[(u16, u16)] = &[
    (0, 3), (1, 3), (2, 12), (3, 3), (4, 3), (5, 3), (6, 3), (7, 3), (8, 3), (9, 3), (10, 3),
    (11, 3), (12, 3), (13, 3), (14, 3), (15, 3), (16, 12), (17, 12), (18, 3), (19, 3), (20, 3),
    (21, 3), (22, 3), (23, 3), (24, 3), (25, 1), (26, 12), (27, 3), (28, 3), (29, 3), (30, 3),
    (31, 3), (32, 3), (33, 3), (34, 3), (35, 3), (36, 3), (37, 159), (38, 159), (39, 159),
    (129, 3), (130, 12), (131, 3), (132, 3), (133, 3), (134, 3), (140, 3), (149, 3), (151, 3),
    (155, 3), (156, 3), (157, 3), (158, 3), (160, 3), (161, 3), (162, 3), (163, 3), (164, 3),
    (165, 159), (166, 159), (167, 159),
];

/// Hardened clay, the mesa filler.
const _ID_HARDENED_CLAY: u16 = 159;

fn lookup(table: &[(u16, u16)], biome: u16, fallback: u16) -> u16 {
    table
        .iter()
        .find(|(id, _)| *id == biome)
        .map(|(_, block)| *block)
        .unwrap_or(fallback)
}

/// Draw counts, for the diagnostic that compares the stream against vanilla's.
pub mod log {
    use std::sync::atomic::{AtomicU64, Ordering};

    pub static DOUBLES: AtomicU64 = AtomicU64::new(0);
    pub static INTS5: AtomicU64 = AtomicU64::new(0);
    pub static INTS4: AtomicU64 = AtomicU64::new(0);
    pub static FOUR_COLUMNS: AtomicU64 = AtomicU64::new(0);

    pub fn reset() {
        DOUBLES.store(0, Ordering::Relaxed);
        INTS5.store(0, Ordering::Relaxed);
        INTS4.store(0, Ordering::Relaxed);
        FOUR_COLUMNS.store(0, Ordering::Relaxed);
    }

    pub fn snapshot() -> (u64, u64, u64, u64) {
        (
            DOUBLES.load(Ordering::Relaxed),
            INTS5.load(Ordering::Relaxed),
            INTS4.load(Ordering::Relaxed),
            FOUR_COLUMNS.load(Ordering::Relaxed),
        )
    }
}

/// The top block of a biome, which the carver puts back when it opens a cave mouth.
pub fn top_block(biome: i32) -> u16 {
    lookup(TOP, biome.clamp(0, 255) as u16, crate::blocks::ID_GRASS)
}

/// The chunk random, seeded exactly as `func_73154_d` does.
pub fn chunk_random(chunk_x: i32, chunk_z: i32) -> JavaRandom {
    JavaRandom::new(i64::from(chunk_x) * 341_873_128_712 + i64::from(chunk_z) * 132_897_987_541)
}

#[inline]
fn column_index(x: usize, y: usize, z: usize) -> usize {
    (y << 8) | (z << 4) | x
}

/// One column of `func_180628_b`.
#[allow(clippy::too_many_arguments)]
fn column(
    random: &mut JavaRandom,
    blocks: &mut [Block],
    x: usize,
    z: usize,
    top_id: u16,
    filler_id: u16,
    temperature: f32,
    sea_level: i32,
    noise: f64,
) {
    // Java's `(int)` cast truncates toward zero, so this is not a floor.
    let jitter = random.next_double();
    log::DOUBLES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let depth = (noise / 3.0 + 3.0 + jitter * 0.25) as i32;

    let mut top: Option<u16> = Some(top_id);
    let mut filler = filler_id;
    let mut k: i32 = -1;

    for y in (0..256i32).rev() {
        // The draw happens on every iteration, whatever the branch below does.
        let bound5 = random.next_int_bound(5);
        log::INTS5.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if y <= bound5 {
            blocks[column_index(x, y as usize, z)] = Block::new(ID_BEDROCK, 0);
            continue;
        }
        let current = blocks[column_index(x, y as usize, z)].id();
        if current == ID_AIR {
            k = -1;
        } else if current == ID_STONE {
            if k == -1 {
                if depth <= 0 {
                    top = None;
                    filler = ID_STONE;
                } else if y >= sea_level - 4 && y <= sea_level + 1 {
                    top = Some(top_id);
                    filler = filler_id;
                }
                if y < sea_level && (top.is_none() || top == Some(ID_AIR)) {
                    top = Some(if temperature < 0.15 { ID_ICE } else { ID_WATER });
                }
                k = depth;
                if y >= sea_level - 1 {
                    if let Some(block) = top {
                        blocks[column_index(x, y as usize, z)] = Block::new(block, 0);
                    }
                } else if y < sea_level - 7 - depth {
                    top = None;
                    filler = ID_STONE;
                    blocks[column_index(x, y as usize, z)] = Block::new(ID_GRAVEL, 0);
                } else {
                    blocks[column_index(x, y as usize, z)] = Block::new(filler, 0);
                }
            } else if k > 0 {
                k -= 1;
                blocks[column_index(x, y as usize, z)] = Block::new(filler, 0);
                if k == 0 && filler == ID_SAND {
                    log::INTS4.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    log::FOUR_COLUMNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    k = random.next_int_bound(4) + (y - 63).max(0);
                    filler = ID_SANDSTONE;
                }
            }
        }
    }
}

/// `func_180517_a`: the surface pass over one chunk.
///
/// `biomes` is indexed the way this crate's layer sources return data, `[z][x]`. The
/// surface depth perlin is built here rather than passed in, because it belongs to
/// the same chunk and the same random state.
pub fn replace_blocks_for_biome(
    seed: i64,
    chunk_x: i32,
    chunk_z: i32,
    blocks: &mut [Block],
    biomes: &[i32; 256],
    sea_level: i32,
) {
    let mut random = chunk_random(chunk_x, chunk_z);
    let mut perlin_seed = JavaRandom::new(seed);
    // The generators before the perlin are constructed to reach the same random
    // state ChunkProviderGenerate is in by the time it makes the perlin.
    let _a = crate::noise::Octaves::new(&mut perlin_seed, 16);
    let _b = crate::noise::Octaves::new(&mut perlin_seed, 16);
    let _c = crate::noise::Octaves::new(&mut perlin_seed, 8);
    let perlin = crate::simplex::Perlin::new(&mut perlin_seed, 4);
    let mut depth_noise = [0.0f64; 256];
    perlin.fill(
        &mut depth_noise,
        f64::from(chunk_x * 16),
        f64::from(chunk_z * 16),
        16,
        16,
        0.03125 * 2.0,
        0.03125 * 2.0,
        1.0,
    );
    let _ = (_a, _b, _c);

    // Hypothesis test: the stream is attached to columns, so if vanilla iterates z
    // outside and x inside, every column's draws are offset from mine. Swapping is
    // the cheapest way to find out which it is.
    for z in 0..16usize {
        for x in 0..16usize {
            let biome = biomes[x + z * 16].clamp(0, 255) as u16;
            let top_id = lookup(TOP, biome, crate::blocks::ID_GRASS);
            let filler_id = lookup(FILLER, biome, crate::blocks::ID_DIRT);
            let temperature = crate::biome::Biome::by_id(biome as u8)
                .map(|b| b.temperature)
                .or_else(|| crate::biome::Biome::by_id((biome & 127) as u8).map(|b| b.temperature))
                .unwrap_or(0.5);
            let index = x * 16 + z;
            column(
                &mut random,
                blocks,
                x,
                z,
                top_id,
                filler_id,
                temperature,
                sea_level,
                depth_noise[index],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn biome_tables_cover_the_common_biomes() {
        for biome in [0u16, 1, 2, 5, 14, 16, 25, 35, 37, 129, 130, 165] {
            assert!(TOP.iter().any(|(id, _)| *id == biome), "top {biome}");
            assert!(FILLER.iter().any(|(id, _)| *id == biome), "filler {biome}");
        }
        assert_eq!(lookup(TOP, 2, 2), ID_SAND, "desert top is sand");
        assert_eq!(lookup(TOP, 0, 2), 2, "ocean top is grass");
        assert_eq!(lookup(FILLER, 37, 3), _ID_HARDENED_CLAY, "mesa filler");
        assert_eq!(lookup(TOP, 14, 2), ID_MYCELIUM);
    }

    #[test]
    fn the_chunk_random_matches_the_formula() {
        let mut random = chunk_random(3, -7);
        let mut expected = JavaRandom::new(3 * 341_873_128_712 - 7 * 132_897_987_541);
        for _ in 0..4 {
            assert_eq!(random.next_int(), expected.next_int());
        }
    }
}
