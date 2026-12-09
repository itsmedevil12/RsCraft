//! Carves one chunk with the cave debug line on, for comparing room windows.

use rscraft_worldgen::density::DensityField;
use rscraft_worldgen::layer::overworld;
use rscraft_worldgen::surface_layers::replace_blocks_for_biome;
use rscraft_worldgen::SEA_LEVEL;

fn main() {
    let seed = 12345i64;
    let cx: i32 = std::env::args().nth(1).and_then(|v| v.parse().ok()).unwrap_or(-28);
    let cz: i32 = std::env::args().nth(2).and_then(|v| v.parse().ok()).unwrap_or(-4);
    let mut biomes = overworld(seed);
    biomes.init_world_seed(seed);
    let mut field = DensityField::new(seed);
    let grid = biomes.get_ints(cx * 4 - 2, cz * 4 - 2, 10, 10);
    let mut biome_grid = [0i32; 100];
    biome_grid.copy_from_slice(&grid[..100]);
    field.initialize(cx, cz, &biome_grid);
    let mut blocks = vec![rscraft_worldgen::blocks::AIR; rscraft_worldgen::generate::CHUNK_VOLUME];
    field.fill_terrain(&mut blocks);
    let surface = biomes.get_ints(cx * 16, cz * 16, 16, 16);
    let mut biome_map = [0i32; 256];
    biome_map.copy_from_slice(&surface[..256]);
    replace_blocks_for_biome(seed, cx, cz, &mut blocks, &biome_map, i32::from(SEA_LEVEL));
    let before: u64 = blocks.iter().filter(|b| b.id() == 0).count() as u64;
    rscraft_worldgen::caves_gen::carve(seed, cx, cz, &mut blocks, &biome_map);
    rscraft_worldgen::ravines_gen::carve(seed, cx, cz, &mut blocks);
    let after: u64 = blocks.iter().filter(|b| b.id() == 0).count() as u64;
    println!("air before {} after {} (carved {})", before, after, after - before);
    let _ = blocks;
}
