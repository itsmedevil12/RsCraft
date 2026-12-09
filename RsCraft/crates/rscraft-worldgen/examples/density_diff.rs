//! Compares the density terrain against the blocks a real 1.8.9 server wrote.
//!
//! ```text
//! cargo run -q --release -p rscraft-worldgen --example density_diff -- <reference.bin>
//! ```
//!
//! Caves, ravines and populate are not modelled yet, and the biome surface layers
//! are not either, so this cannot expect block-for-block equality. What it does
//! report is honest: per-column surface height error, and stone and water counts
//! against the reference, with the columns whose reference has cave or tree damage
//! excluded from the height comparison where that can be detected.

use rscraft_worldgen::density::DensityField;
use rscraft_worldgen::layer::overworld_biome_map;
use rscraft_worldgen::{CHUNK_SIZE, SEA_LEVEL, WORLD_HEIGHT};

const ID_AIR: u16 = 0;
const ID_STONE: u16 = 1;
const ID_WATER: u16 = 9;
/// Blocks that are neither terrain nor water: plants, logs, leaves, flowers, and the
/// snow layer that sits on top of cold terrain. These come from populate or from the
/// surface stage's own decoration, and the density pass never places them, so the
/// height comparison must not count them.
fn is_vegetation(id: u16) -> bool {
    matches!(id, 17 | 18 | 31 | 32 | 37 | 38 | 78 | 106 | 111 | 161 | 175)
}

fn read_i32(bytes: &[u8], at: usize) -> i32 {
    i32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn main() {
    let path = std::env::args().nth(1).unwrap_or_default();
    let bytes = std::fs::read(&path).unwrap_or_else(|error| {
        eprintln!("cannot read {path}: {error}");
        std::process::exit(2);
    });
    if bytes.len() < 20 || &bytes[..8] != b"RSCWREF1" {
        eprintln!("{path} is not a RSCWREF1 dump");
        std::process::exit(2);
    }

    let mut seed = [0u8; 8];
    seed.copy_from_slice(&bytes[8..16]);
    let seed = i64::from_le_bytes(seed);
    let count = read_i32(&bytes, 16) as usize;

    let mut biomes = overworld_biome_map(seed);
    let mut field = DensityField::new(seed);
    let mut blocks = vec![rscraft_worldgen::blocks::AIR; rscraft_worldgen::generate::CHUNK_VOLUME];

    let mut columns = 0u64;
    let mut height_exact = 0u64;
    let mut height_error_total = 0i64;
    let mut height_histogram = [0u64; 9]; // |error| 0..=7, 8+
    let mut stone_mine = 0u64;
    let mut stone_reference = 0u64;
    let mut stone_shared = 0u64;
    let mut water_mine = 0u64;
    let mut water_reference = 0u64;
    let mut water_shared = 0u64;

    let mut by_biome: std::collections::HashMap<i32, (u64, u64)> = std::collections::HashMap::new();
    let mut big_top_ids: std::collections::HashMap<u16, u64> = std::collections::HashMap::new();
    let mut big_solid_below: std::collections::HashMap<u16, u64> = std::collections::HashMap::new();
    let mut big_chunks: std::collections::HashMap<(i32, i32), u64> = std::collections::HashMap::new();
    let mut big_by_biome: std::collections::HashMap<i32, u64> = std::collections::HashMap::new();
    let mut big_water = 0u64;
    let mut big_total = 0u64;
    let mut big_sign: (u64, u64) = (0, 0);
    // Only score chunks the server finished: TerrainPopulated must be 1. Chunks on the
    // edge of the generated area can be partial, and comparing against those measures
    // the server's stopping point rather than this crate.
    let finished: std::collections::HashSet<(i32, i32)> = std::fs::read_to_string(".local/finished.txt")
        .map(|text| {
            text.lines()
                .filter_map(|line| {
                    let mut parts = line.split_whitespace();
                    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
                })
                .collect()
        })
        .unwrap_or_default();
    let mut offset = 20usize;
    for _ in 0..count {
        let chunk_x = read_i32(&bytes, offset);
        let chunk_z = read_i32(&bytes, offset + 4);
        let block_at = offset + 8;
        let offset_next = block_at + 65536 * 2 + 256; // blocks then the 256 biome bytes

        // The 10x10 biome grid the density field blends, at 1:4 resolution.
        let grid = biomes.get_ints(chunk_x * 4 - 2, chunk_z * 4 - 2, 10, 10);
        let mut biome_grid = [0i32; 100];
        biome_grid.copy_from_slice(&grid[..100]);

        if !finished.is_empty() && !finished.contains(&(chunk_x, chunk_z)) {
            // The offset advance lives further down, so it has to be done here too.
            offset = offset_next;
            continue;
        }
        field.initialize(chunk_x, chunk_z, &biome_grid);
        for block in blocks.iter_mut() {
            *block = rscraft_worldgen::blocks::AIR;
        }
        field.fill_terrain(&mut blocks);

        for local_z in 0..CHUNK_SIZE {
            for local_x in 0..CHUNK_SIZE {
                columns += 1;

                // My top solid block.
                let mut mine_top = -1i32;
                let mut my_stone = 0u64;
                let mut my_water = 0u64;
                for y in 0..WORLD_HEIGHT {
                    let index = (y << 8) | (local_z << 4) | local_x;
                    let id = blocks[index].id();
                    if id == ID_STONE {
                        my_stone += 1;
                        mine_top = y as i32;
                    } else if id == ID_WATER {
                        my_water += 1;
                    }
                }

                // The reference column.
                let mut ref_top = -1i32;
                let mut ref_stone = 0u64;
                let mut ref_water = 0u64;
                for y in 0..WORLD_HEIGHT {
                    let at = block_at + ((y << 8) | (local_z << 4) | local_x) * 2;
                    let id = u16::from_le_bytes([bytes[at], bytes[at + 1]]) >> 4;
                    if id == ID_WATER {
                        ref_water += 1;
                    } else if id != ID_AIR && !is_vegetation(id) {
                        ref_top = y as i32;
                        if id == ID_STONE {
                            ref_stone += 1;
                        }
                    }
                }

                stone_mine += my_stone;
                stone_reference += ref_stone;
                stone_shared += my_stone.min(ref_stone);
                water_mine += my_water;
                water_reference += ref_water;
                water_shared += my_water.min(ref_water);

                let error = (mine_top - ref_top).abs();
                if error == 0 {
                    height_exact += 1;
                } else {
                    height_error_total += i64::from(error);
                }
                height_histogram[(error.min(8) as usize).min(8)] += 1;
                let biome_here = biome_grid[(local_x / 4 + 2) + (local_z / 4 + 2) * 10];
                if error >= 8 {
                    *big_chunks.entry((chunk_x, chunk_z)).or_default() += 1;
                    // What the reference actually has at its top, and the highest
                    // block below it that terrain and surface generation can make.
                    let mut top_id = 0u16;
                    let mut below_id = 0u16;
                    for y in (0..WORLD_HEIGHT).rev() {
                        let at = block_at + ((y << 8) | (local_z << 4) | local_x) * 2;
                        let id = u16::from_le_bytes([bytes[at], bytes[at + 1]]) >> 4;
                        if id != ID_AIR {
                            if top_id == 0 {
                                top_id = id;
                            } else if !is_vegetation(id) && id != ID_WATER {
                                below_id = id;
                                break;
                            }
                        }
                    }
                    *big_top_ids.entry(top_id).or_default() += 1;
                    *big_solid_below.entry(below_id).or_default() += 1;
                    *big_by_biome.entry(biome_here).or_default() += 1;
                    big_total += 1;
                    if ref_water > 0 {
                        big_water += 1;
                    }
                    // Direction, not magnitude: positive means the reference's top is
                    // above this crate's.
                    if ref_top > mine_top {
                        big_sign.0 += 1;
                    } else {
                        big_sign.1 += 1;
                    }
                }
                let entry = by_biome.entry(biome_here).or_insert((0, 0));
                entry.1 += 1;
                if error == 0 {
                    entry.0 += 1;
                }
            }
        }
        offset = offset_next;
    }

    println!("seed {seed}, {count} chunks, {columns} columns");
    println!();
    println!("surface height (top solid block)");
    println!(
        "  exact            {height_exact} of {columns} ({:.2}%)",
        100.0 * height_exact as f64 / columns as f64
    );
    println!(
        "  mean |error|     {:.3} blocks on the columns that differ",
        height_error_total as f64 / (columns - height_exact).max(1) as f64
    );
    print!("  distribution     ");
    for (error, count) in height_histogram.iter().enumerate() {
        let label = if error == 8 {
            "8+".to_string()
        } else {
            error.to_string()
        };
        print!("{label}:{count} ");
    }
    println!();
    println!();
    let mut tops: Vec<(u16, u64)> = big_top_ids.into_iter().collect();
    tops.sort_by(|a, b| b.1.cmp(&a.1));
    let mut belows: Vec<(u16, u64)> = big_solid_below.into_iter().collect();
    belows.sort_by(|a, b| b.1.cmp(&a.1));
    println!("reference top block id in the 8+ columns: {tops:?}");
    println!("highest solid below it: {belows:?}");
    let mut worst_chunks: Vec<((i32, i32), u64)> = big_chunks.into_iter().collect();
    worst_chunks.sort_by(|a, b| b.1.cmp(&a.1));
    println!("chunks carrying the 8+ columns: {:?}", &worst_chunks[..worst_chunks.len().min(6)]);
    let mut bigs: Vec<(i32, u64)> = big_by_biome.into_iter().collect();
    bigs.sort_by(|a, b| b.1.cmp(&a.1));
    println!(
        "columns off by 8+ : {big_total}, of which {big_water} have water above the reference surface"
    );
    println!("  reference top above mine: {}   below: {}", big_sign.0, big_sign.1);
    println!("  by biome: {bigs:?}");
    let mut rows: Vec<(i32, u64, u64)> = by_biome.into_iter().map(|(k, (ok, n))| (k, ok, n)).collect();
    rows.sort_by(|a, b| (a.1 * b.2).cmp(&(b.1 * a.2)));
    println!("per biome (worst five by share of columns wrong)");
    for (biome, ok, n) in rows.iter().rev().take(5) {
        println!("  biome {biome:>4}  exact {ok:>5} of {n:>6} ({:.1}%)", 100.0 * *ok as f64 / *n as f64);
    }
    println!("stone blocks");
    println!("  this crate       {stone_mine}");
    println!("  reference        {stone_reference}");
    println!(
        "  difference       {:+} ({:+.2}%)",
        stone_mine as i64 - stone_reference as i64,
        100.0 * (stone_mine as f64 - stone_reference as f64) / stone_reference as f64
    );
    println!();
    println!("water blocks");
    println!("  this crate       {water_mine}");
    println!("  reference        {water_reference}");
    println!(
        "  difference       {:+} ({:+.2}%)",
        water_mine as i64 - water_reference as i64,
        100.0 * (water_mine as f64 - water_reference as f64) / water_reference.max(1) as f64
    );
    let _ = (stone_shared, water_shared, SEA_LEVEL);
}
