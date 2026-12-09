use rscraft_worldgen::density::DensityField;
use rscraft_worldgen::layer::overworld_biome_map;
use rscraft_worldgen::WORLD_HEIGHT;

fn main() {
    let seed = 12345;
    let mut biomes = overworld_biome_map(seed);
    let grid = biomes.get_ints(0 * 4 - 2, 0 * 4 - 2, 10, 10);
    println!("biome grid distinct {:?}", {
        let mut v: Vec<i32> = grid.iter().copied().collect();
        v.sort_unstable();
        v.dedup();
        v
    });
    let mut field = DensityField::new(seed);
    let mut g = [0i32; 100];
    g.copy_from_slice(&grid[..100]);
    field.initialize(0, 0, &g);
    let f = field.field();
    let min = f.iter().cloned().fold(f64::INFINITY, f64::min);
    let max = f.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let mean: f64 = f.iter().sum::<f64>() / f.len() as f64;
    println!("field min {min:.3} max {max:.3} mean {mean:.3}");
    let mut blocks = vec![rscraft_worldgen::blocks::AIR; rscraft_worldgen::generate::CHUNK_VOLUME];
    field.fill_terrain(&mut blocks);
    for x in [0usize, 8] {
        let mut tops = Vec::new();
        for z in 0..4 {
            let mut top = -1;
            for y in (0..WORLD_HEIGHT).rev() {
                if blocks[(y << 8) | (z << 4) | x].id() == 1 {
                    top = y as i32;
                    break;
                }
            }
            tops.push(top);
        }
        println!("column tops at x={x}: {tops:?}");
    }
}
