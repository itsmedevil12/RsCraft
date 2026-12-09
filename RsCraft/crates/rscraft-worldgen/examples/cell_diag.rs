//! Prints the cell (0,0) intermediates next to vanilla's, one expression at a time.
use rscraft_worldgen::density::DensityField;
use rscraft_worldgen::layer::overworld_biome_map;

fn main() {
    let path = std::env::args().nth(1).unwrap_or_else(|| ".local/mc189/probe/density.txt".into());
    let text = std::fs::read_to_string(&path).unwrap();
    let mut biomes = overworld_biome_map(12345);
    let mut field = DensityField::new(12345);
    let pairs: Vec<(i32, i32)> = if std::env::args().count() >= 4 {
        let a: i32 = std::env::args().nth(2).unwrap().parse().unwrap();
        let b: i32 = std::env::args().nth(3).unwrap().parse().unwrap();
        vec![(a, b)]
    } else {
        vec![(0, 0), (-13, -2)]
    };
    for (cx, cz) in pairs {
        let grid = biomes.get_ints(cx * 4 - 2, cz * 4 - 2, 10, 10);
        let mut g = [0i32; 100];
        g.copy_from_slice(&grid[..100]);
        field.initialize(cx, cz, &g);
        let d = field.cell_diagnostics();
        let key = format!("CELL_A_{cx}_{cz} ");
        let line = text.lines().find(|l| l.starts_with(&key)).unwrap();
        let want = |name: &str| -> f64 {
            let parts: Vec<&str> = line.split_whitespace().collect();
            let i = parts.iter().position(|p| *p == name).unwrap();
            parts[i + 1].parse().unwrap()
        };
        let key_b = format!("CELL_B_{cx}_{cz} ");
        let line_b = text.lines().find(|l| l.starts_with(&key_b)).unwrap();
        let want_b = |name: &str| -> f64 {
            let parts: Vec<&str> = line_b.split_whitespace().collect();
            let i = parts.iter().position(|p| *p == name).unwrap();
            parts[i + 1].parse().unwrap()
        };
        println!("chunk ({cx},{cz})");
        println!(
            "  weightSum    vanilla {:.9}  mine {:.9}  {}",
            want("weightSum"),
            d.weight_sum,
            cmp(want("weightSum"), f64::from(d.weight_sum))
        );
        println!(
            "  baseSumRaw   vanilla {:.9}  mine {:.9}  {}",
            want("baseSumRaw"),
            d.base_sum,
            cmp(want("baseSumRaw"), f64::from(d.base_sum))
        );
        println!(
            "  variationRaw vanilla {:.9}  mine {:.9}  {}",
            want("variationSumRaw"),
            d.variation_sum,
            cmp(want("variationSumRaw"), f64::from(d.variation_sum))
        );
        println!(
            "  depth        vanilla {:.6}  mine {:.6}  {}",
            want("depth"),
            d.depth,
            cmp(want("depth"), d.depth)
        );
        println!(
            "  baseAfter    vanilla {:.9}  mine {:.9}  {}",
            want_b("baseAfter"),
            d.base_after,
            cmp(want_b("baseAfter"), d.base_after)
        );
        println!(
            "  pivot        vanilla {:.9}  mine {:.9}  {}",
            want_b("pivot"),
            d.pivot,
            cmp(want_b("pivot"), d.pivot)
        );
    }
}

fn cmp(a: f64, b: f64) -> &'static str {
    if a == b {
        "same"
    } else if (a - b).abs() < 1e-6 {
        "close"
    } else {
        "DIFFERS"
    }
}
