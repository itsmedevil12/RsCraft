//! Prints the first blocks of a few columns after density plus surface layers.

use rscraft_worldgen::density::DensityField;
use rscraft_worldgen::layer::overworld;
use rscraft_worldgen::surface_layers::replace_blocks_for_biome;
use rscraft_worldgen::SEA_LEVEL;

fn main() {
    let seed = 12345i64;
    let (cx, cz) = (-28, -4);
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
    for (x, z) in [(0usize, 0usize), (1, 1), (8, 8), (15, 15)] {
        let column: Vec<u16> = (0..12).map(|y| blocks[(y << 8) | (z << 4) | x].id()).collect();
        println!("column x{x} z{z}: {column:?}   biome {}", biome_map[x + z * 16]);
    }
}
