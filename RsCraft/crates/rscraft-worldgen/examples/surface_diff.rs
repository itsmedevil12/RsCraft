//! Compares the surface pass against a real server, mismatch by block type.
//!
//! Density first, then bedrock and the surface layers, then a per-block comparison
//! against the 625 chunks in the reference dump. Mismatches are counted by the pair
//! of ids, which is what shows whether a biome is placing the wrong top or filler,
//! whether the depth is off, or whether the only remaining difference is the caves.

use rscraft_worldgen::density::DensityField;
use rscraft_worldgen::layer::overworld;
use rscraft_worldgen::surface_layers::replace_blocks_for_biome;
use rscraft_worldgen::{CHUNK_SIZE, SEA_LEVEL, WORLD_HEIGHT};

use std::collections::HashMap;

fn read_i32(bytes: &[u8], at: usize) -> i32 {
    i32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

const NAMES: &[(u16, &str)] = &[
    (0, "air"),
    (1, "stone"),
    (2, "grass"),
    (3, "dirt"),
    (7, "bedrock"),
    (9, "water"),
    (12, "sand"),
    (13, "gravel"),
    (24, "sandstone"),
    (79, "ice"),
    (110, "mycelium"),
    (159, "hardened_clay"),
];

fn name(id: u16) -> String {
    NAMES
        .iter()
        .find(|(value, _)| *value == id)
        .map(|(_, n)| (*n).to_string())
        .unwrap_or_else(|| format!("id{id}"))
}

fn main() {
    let path = std::env::args().nth(1).unwrap_or_default();
    let bytes = std::fs::read(&path).unwrap_or_else(|error| {
        eprintln!("cannot read {path}: {error}");
        std::process::exit(2);
    });
    let mut seed = [0u8; 8];
    seed.copy_from_slice(&bytes[8..16]);
    let seed = i64::from_le_bytes(seed);
    let count = read_i32(&bytes, 16) as usize;

    // Only score chunks whose eight neighbours were all generated: a chunk on the
    // edge of the dumped area can differ for reasons that are not this crate's fault.
    let mut present: std::collections::HashSet<(i32, i32)> = std::collections::HashSet::new();
    {
        let mut at = 20usize;
        for _ in 0..count {
            present.insert((read_i32(&bytes, at), read_i32(&bytes, at + 4)));
            at += 8 + 65536 * 2 + 256;
        }
    }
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
    let interior = |x: i32, z: i32| {
        finished.contains(&(x, z))
            && (-1..=1).all(|dx| (-1..=1).all(|dz| present.contains(&(x + dx, z + dz))))
    };

    let mut biomes = overworld(seed);
    biomes.init_world_seed(seed);
    let mut field = DensityField::new(seed);
    let mut blocks = vec![rscraft_worldgen::blocks::AIR; rscraft_worldgen::generate::CHUNK_VOLUME];

    let mut scored = 0u64;
    let mut matching = 0u64;
    let mut total = 0u64;
    let mut pairs: HashMap<(u16, u16), u64> = HashMap::new();
    let mut seen: HashMap<i32, u64> = HashMap::new();
    let mut biome_total = 0u64;
    let _ = 0;
    let mut biome_matching = 0u64;
    let mut biome_examples: Vec<(i32, i32, usize, usize, i32, i32)> = Vec::new();
    let mut per_chunk: Vec<(i32, i32, u64, HashMap<(u16, u16), u64>)> = Vec::new();
    let mut bedrock_by_y = [0u64; 8];

    let mut offset = 20usize;
    for _ in 0..count {
        let chunk_x = read_i32(&bytes, offset);
        let chunk_z = read_i32(&bytes, offset + 4);
        let block_at = offset + 8;
        offset = block_at + 65536 * 2 + 256;

        let grid = biomes.get_ints(chunk_x * 4 - 2, chunk_z * 4 - 2, 10, 10);
        let mut biome_grid = [0i32; 100];
        biome_grid.copy_from_slice(&grid[..100]);
        if !interior(chunk_x, chunk_z) {
            continue;
        }
        scored += 1;
        field.initialize(chunk_x, chunk_z, &biome_grid);

        for block in blocks.iter_mut() {
            *block = rscraft_worldgen::blocks::AIR;
        }
        field.fill_terrain(&mut blocks);

        // The surface stage wants the 1:1 biome map for this chunk, laid out [z][x],
        // which is what a layer source already returns.
        let surface_biomes = biomes.get_ints(chunk_x * 16, chunk_z * 16, 16, 16);
        let mut biome_map = [0i32; 256];
        biome_map.copy_from_slice(&surface_biomes[..256]);
        for biome in biome_map {
            *seen.entry(biome).or_default() += 1;
        }
        // The dump carries the true 1:1 biomes, 256 bytes right after the blocks.
        for z in 0..16usize {
            for x in 0..16usize {
                let truth = i32::from(bytes[block_at + 65536 * 2 + (z << 4) + x]);
                biome_total += 1;
                if truth == biome_map[x + z * 16] {
                    biome_matching += 1;
                } else if biome_examples.len() < 6 {
                    biome_examples.push((chunk_x, chunk_z, x, z, truth, biome_map[x + z * 16]));
                }
            }
        }
        replace_blocks_for_biome(
            seed,
            chunk_x,
            chunk_z,
            &mut blocks,
            &biome_map,
            i32::from(SEA_LEVEL),
        );

        let mut chunk_pairs: HashMap<(u16, u16), u64> = HashMap::new();
        let mut chunk_mismatch = 0u64;
        // Caves are opt-in while unverified: WITH_CAVES=1 runs the carver.
        if std::env::var_os("WITH_CAVES").is_some() {
            rscraft_worldgen::caves_gen::carve(seed, chunk_x, chunk_z, &mut blocks, &biome_map);
            rscraft_worldgen::ravines_gen::carve(seed, chunk_x, chunk_z, &mut blocks);
        }

        for y in 0..WORLD_HEIGHT {
            for z in 0..CHUNK_SIZE {
                for x in 0..CHUNK_SIZE {
                    let index = (y << 8) | (z << 4) | x;
                    let mine = blocks[index].id();
                    let at = block_at + index * 2;
                    let reference = u16::from_le_bytes([bytes[at], bytes[at + 1]]) >> 4;
                    total += 1;
                    if mine == reference {
                        matching += 1;
                    } else {
                        *pairs.entry((reference, mine)).or_default() += 1;
                        *chunk_pairs.entry((reference, mine)).or_default() += 1;
                        if y < 8 && (reference == 7 || mine == 7) {
                            bedrock_by_y[y] += 1;
                        }
                        chunk_mismatch += 1;
                    }
                }
            }
        }
        per_chunk.push((chunk_x, chunk_z, chunk_mismatch, chunk_pairs));
    }

    println!(
        "biomes matching {biome_matching} of {biome_total}; examples {biome_examples:?}"
    );
    let mut histogram: Vec<(i32, u64)> = seen.into_iter().collect();
    histogram.sort_by(|a, b| b.1.cmp(&a.1));
    println!("biomes seen (top twelve): {histogram:?}");
    let (doubles, ints5, ints4, four_columns) = rscraft_worldgen::surface_layers::log::snapshot();
    println!(
        "draws: nextDouble {doubles}  nextInt(5) {ints5}  nextInt(4) {ints4} in {four_columns} columns"
    );
    println!(
        "per chunk: nextDouble {:.1}  nextInt(5) {:.1}  nextInt(4) {:.3}",
        doubles as f64 / count as f64,
        ints5 as f64 / count as f64,
        ints4 as f64 / count as f64
    );
    println!(
        "blocks matching {matching} of {total} ({:.2}%)",
        100.0 * matching as f64 / total as f64
    );
    {
        let (rooms, carved, wet) = rscraft_worldgen::caves_gen::log::snapshot();
        println!("cave rooms stepped {rooms}, blocks carved {carved}, wet aborts {wet}");
    }
    println!("bedrock mismatches by y (0..7): {bedrock_by_y:?}");
    per_chunk.sort_by(|a, b| b.2.cmp(&a.2));
    println!("worst ten chunks by mismatching blocks");
    for (chunk_x, chunk_z, mismatched, chunk_pairs) in per_chunk.iter().take(10) {
        let mut top: Vec<((u16, u16), u64)> = chunk_pairs.clone().into_iter().collect();
        top.sort_by(|a, b| b.1.cmp(&a.1));
        let shown: Vec<String> = top
            .iter()
            .take(3)
            .map(|((reference, mine), count)| format!("{}->{} {count}", name(*reference), name(*mine)))
            .collect();
        println!(
            "  ({chunk_x:>4},{chunk_z:>4})  {mismatched:>5} of 65536   {}",
            shown.join("  ")
        );
    }
    let clean = per_chunk.iter().filter(|(_, _, m, _)| *m == 0).count();
    println!("chunks with no mismatching block at all: {clean} of {scored} scored (interior only)");

    let mut worst: Vec<((u16, u16), u64)> = pairs.into_iter().collect();
    worst.sort_by(|a, b| b.1.cmp(&a.1));
    println!("reference -> mine, worst ten");
    for ((reference, mine), count) in worst.into_iter().take(10) {
        println!("  {:>18} -> {:<18} {count}", name(reference), name(mine));
    }
}
