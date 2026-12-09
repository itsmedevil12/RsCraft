use rscraft_worldgen::density::DensityField;
use rscraft_worldgen::layer::overworld_biome_map;
fn main() {
    let text = std::fs::read_to_string(".local/mc189/probe/density.txt").unwrap();
    let mut biomes = overworld_biome_map(12345);
    let mut field = DensityField::new(12345);
    for (cx, cz) in [(0, 0), (-13, -2)] {
        let grid = biomes.get_ints(cx * 4 - 2, cz * 4 - 2, 10, 10);
        let mut g = [0i32; 100];
        g.copy_from_slice(&grid[..100]);
        field.initialize(cx, cz, &g);
        let key = format!("HEAD_{cx}_{cz} ");
        let line = text.lines().find(|l| l.starts_with(&key)).unwrap();
        let want: Vec<f64> = line[key.len()..].split_whitespace().map(|v| v.parse().unwrap()).collect();
        let mine: Vec<f64> = (0..10).map(|i| field.field()[i * 33]).collect();
        println!("chunk ({cx},{cz})  i: vanilla vs mine");
        for i in 0..10 {
            let d = mine[i] - want[i];
            println!("  i={i} k=0: {:>12.4} {:>12.4}  diff {:+.4}", want[i], mine[i], d);
        }
    }
}
