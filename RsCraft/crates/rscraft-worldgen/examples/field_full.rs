//! Prints all 825 density nodes for one chunk, to diff against vanilla's.

use rscraft_worldgen::density::DensityField;
use rscraft_worldgen::layer::overworld_biome_map;

fn main() {
    let cx: i32 = std::env::args().nth(1).and_then(|v| v.parse().ok()).unwrap_or(-28);
    let cz: i32 = std::env::args().nth(2).and_then(|v| v.parse().ok()).unwrap_or(9);
    let mut biomes = overworld_biome_map(12345);
    let mut field = DensityField::new(12345);
    let grid = biomes.get_ints(cx * 4 - 2, cz * 4 - 2, 10, 10);
    let mut g = [0i32; 100];
    g.copy_from_slice(&grid[..100]);
    field.initialize(cx, cz, &g);
    let values: Vec<String> = field.field().iter().map(|v| format!("{v}")).collect();
    println!("FIELDFULL_{cx}_{cz} {}", values.join(" "));
}
