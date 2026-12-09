//! Compares the 10x10 biome grid the density field blends against vanilla's.
use rscraft_worldgen::layer::overworld_biome_map;

fn main() {
    let text = std::fs::read_to_string(".local/mc189/probe/density.txt").unwrap();
    let mut layer = overworld_biome_map(12345);
    let mut bad = 0;
    for (cx, cz) in [(0, 0), (-13, -2), (-27, -4)] {
        let key = format!("GRID_{cx}_{cz} ");
        let line = text.lines().find(|l| l.starts_with(&key)).unwrap();
        let want: Vec<i32> = line[key.len()..]
            .split_whitespace()
            .map(|v| v.parse().unwrap())
            .collect();
        let got = layer.get_ints(cx * 4 - 2, cz * 4 - 2, 10, 10);
        let diffs: Vec<_> = want
            .iter()
            .zip(&got)
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .collect();
        println!("chunk ({cx},{cz}): {} of 100 cells differ", diffs.len());
        for (i, (a, b)) in diffs.iter().take(5) {
            println!("   cell ({},{}) vanilla {a} mine {b}", i % 10, i / 10);
        }
        bad += diffs.len();
    }
    if bad > 0 {
        std::process::exit(1);
    }
}
