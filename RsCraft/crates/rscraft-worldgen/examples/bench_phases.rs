//! Per-phase timing for one chunk, so optimisation targets measurement rather than
//! intuition.
//!
//! ```text
//! cargo run -q --release -p rscraft-worldgen --example bench_phases
//! ```
//!
//! Each phase is run over the same 256-chunk grid the throughput bench uses, timed
//! separately. The phases mirror `WorldGen::chunk` one for one.

use std::time::{Duration, Instant};

use rscraft_worldgen::blocks;
use rscraft_worldgen::caves::Caves;
use rscraft_worldgen::generate::{WorldGen, CHUNK_VOLUME};
use rscraft_worldgen::{CHUNK_SIZE, SEA_LEVEL, WORLD_HEIGHT};
use rscraft_worldgen::surface::Surface;

const SIDE: i32 = 16;
const CHUNKS: u64 = (SIDE * SIDE) as u64;

fn index(x: usize, y: usize, z: usize) -> usize {
    (y << 8) | (z << 4) | x
}

fn main() {
    let generator = WorldGen::new(12345);
    let terrain = generator.terrain();
    let caves = Caves::new(12345);
    let air = blocks::AIR;

    let mut t_biome = Duration::ZERO;
    let mut t_height = Duration::ZERO;
    let mut t_stone = Duration::ZERO;
    let mut t_bedrock = Duration::ZERO;
    let mut t_surface = Duration::ZERO;
    let mut t_caves = Duration::ZERO;
    let mut t_tops = Duration::ZERO;
    let mut t_alloc = Duration::ZERO;
    let origin = -(SIDE / 2);

    for cz in 0..SIDE {
        for cx in 0..SIDE {
            let chunk_x = origin + cx;
            let chunk_z = origin + cz;

            let start = Instant::now();
            let grid = terrain.biome_grid(chunk_x, chunk_z);
            t_biome += start.elapsed();

            let alloc_start = Instant::now();
            let mut blocks = vec![air; CHUNK_VOLUME];
            t_alloc += alloc_start.elapsed();

            let mut biomes = [0u8; 256];
            let mut surface_heights = [0i32; 256];
            let mut flooded = [false; 256];

            let start = Instant::now();
            for local_x in 0..CHUNK_SIZE {
                for local_z in 0..CHUNK_SIZE {
                    let world_x = chunk_x * CHUNK_SIZE as i32 + local_x as i32;
                    let world_z = chunk_z * CHUNK_SIZE as i32 + local_z as i32;
                    biomes[(local_z << 4) | local_x] = terrain.biomes().biome_at(world_x, world_z).id;
                }
            }
            t_biome += start.elapsed();

            let start = Instant::now();
            for local_x in 0..CHUNK_SIZE {
                for local_z in 0..CHUNK_SIZE {
                    let world_x = chunk_x * CHUNK_SIZE as i32 + local_x as i32;
                    let world_z = chunk_z * CHUNK_SIZE as i32 + local_z as i32;
                    let biome = terrain.biomes().biome_at(world_x, world_z);
                    let height = terrain.surface_height_for(biome, world_x, world_z, &grid, (local_x, local_z));
                    let solid_y = (height.floor() as i32).clamp(1, WORLD_HEIGHT as i32 - 2);
                    let column = (local_z << 4) | local_x;
                    surface_heights[column] = solid_y;
                    flooded[column] = solid_y < SEA_LEVEL;
                }
            }
            t_height += start.elapsed();

            let start = Instant::now();
            for local_x in 0..CHUNK_SIZE {
                for local_z in 0..CHUNK_SIZE {
                    let solid_y = surface_heights[(local_z << 4) | local_x] as usize;
                    for y in 1..=solid_y {
                        blocks[index(local_x, y, local_z)] = blocks::STONE;
                    }
                }
            }
            t_stone += start.elapsed();

            let start = Instant::now();
            let mut surface = Surface::new(12345, chunk_x, chunk_z);
            surface.bedrock(&mut blocks);
            t_bedrock += start.elapsed();

            let start = Instant::now();
            for local_x in 0..CHUNK_SIZE {
                for local_z in 0..CHUNK_SIZE {
                    let column = (local_z << 4) | local_x;
                    let biome = rscraft_worldgen::biome::Biome::by_id(biomes[column])
                        .unwrap_or(&rscraft_worldgen::biome::BIOMES[0]);
                    surface.column(&mut blocks, local_x, local_z, surface_heights[column], biome);
                }
            }
            t_surface += start.elapsed();

            let start = Instant::now();
            caves.carve(&mut blocks, chunk_x, chunk_z, &flooded);
            t_caves += start.elapsed();

            let start = Instant::now();
            let mut sink = 0i16;
            for local_x in 0..CHUNK_SIZE {
                for local_z in 0..CHUNK_SIZE {
                    let mut top = -1i16;
                    for y in (0..WORLD_HEIGHT).rev() {
                        if !blocks[index(local_x, y, local_z)].is_air() {
                            top = y as i16;
                            break;
                        }
                    }
                    sink += top;
                }
            }
            t_tops += start.elapsed();
            if sink == 42 {
                eprintln!(" ");
            }
        }
    }

    let mut rows = [
        ("allocate 128 KiB block array", t_alloc),
        ("biome per column (incl. grid)", t_biome),
        ("surface height per column", t_height),
        ("stone fill", t_stone),
        ("bedrock", t_bedrock),
        ("surface layers", t_surface),
        ("caves", t_caves),
        ("column tops", t_tops),
    ];
    rows.sort_by(|a, b| b.1.cmp(&a.1));

    println!("{:<32} {:>12} {:>10}", "phase", "ns/chunk", "share");
    let total: Duration = rows.iter().map(|(_, d)| *d).sum();
    for (name, duration) in rows {
        let per_chunk = duration.as_nanos() / u128::from(CHUNKS);
        let share = 100.0 * duration.as_secs_f64() / total.as_secs_f64();
        println!("{name:<32} {per_chunk:>12} {share:>9.1}%");
    }
    println!("{:<32} {:>12}", "total", total.as_nanos() / u128::from(CHUNKS));
}
