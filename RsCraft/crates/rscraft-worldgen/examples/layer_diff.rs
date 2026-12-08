//! Compares this crate's biome layers against 1.8.9's own classes.
//!
//! ```text
//! cargo run -p rscraft-worldgen --example layer_diff -- <reference.txt>
//! ```
//!
//! The reference is a dump of the real chain after every stage, so a mismatch
//! names the layer that caused it. Exits non-zero on any difference.

use rscraft_worldgen::layer::{
    AddIsland, AddMushroomIsland, AddSnow, DeepOcean, Edge, EdgeMode, Island, LayerSource,
    BiomeEdge, BiomeLayer, RemoveTooMuchOcean, RiverInit, Zoom,
};

/// Builds the stack up to `stage`, mirroring `GenLayer.func_180781_a`.
fn build(stage: u8) -> Box<dyn LayerSource> {
    let mut layer: Box<dyn LayerSource> = Box::new(Island::new(1));
    if stage >= 2 {
        layer = Box::new(Zoom::fuzzy(2000, layer));
    }
    if stage >= 3 {
        layer = Box::new(AddIsland::new(1, layer));
    }
    if stage >= 4 {
        layer = Box::new(Zoom::new(2001, layer));
    }
    if stage >= 5 {
        layer = Box::new(AddIsland::new(2, layer));
    }
    if stage >= 6 {
        layer = Box::new(AddIsland::new(50, layer));
    }
    if stage >= 7 {
        layer = Box::new(AddIsland::new(70, layer));
    }
    if stage >= 8 {
        layer = Box::new(RemoveTooMuchOcean::new(2, layer));
    }
    if stage >= 9 {
        layer = Box::new(AddSnow::new(2, layer));
    }
    if stage >= 10 {
        layer = Box::new(AddIsland::new(3, layer));
    }
    if stage >= 11 {
        layer = Box::new(Edge::new(2, layer, EdgeMode::CoolWarm));
    }
    if stage >= 12 {
        layer = Box::new(Edge::new(2, layer, EdgeMode::HeatIce));
    }
    if stage >= 13 {
        layer = Box::new(Edge::new(3, layer, EdgeMode::Special));
    }
    if stage >= 14 {
        layer = Box::new(Zoom::new(2002, layer));
    }
    if stage >= 15 {
        layer = Box::new(Zoom::new(2003, layer));
    }
    if stage >= 16 {
        layer = Box::new(AddIsland::new(4, layer));
    }
    if stage >= 17 {
        layer = Box::new(AddMushroomIsland::new(5, layer));
    }
    if stage >= 18 {
        layer = Box::new(DeepOcean::new(4, layer));
    }
    // `GenLayerZoom.func_75915_a(1000, parent, 0)` applies zero zooms, so the
    // stage is the identity: layer 18's output feeds RiverInit directly.

    if stage >= 20 {
        layer = Box::new(RiverInit::new(100, layer));
    }
    if stage >= 21 {
        layer = Box::new(BiomeLayer::new(200, layer));
    }
    if stage >= 22 {
        // func_75915_a(1000, parent, 2): two zooms seeded 1000 and 1001.
        layer = Box::new(Zoom::new(1000, layer));
        layer = Box::new(Zoom::new(1001, layer));
    }
    if stage >= 23 {
        layer = Box::new(BiomeEdge::new(1000, layer));
    }
    layer
}

fn run(stage: u8, x: i32, z: i32) -> Vec<i32> {
    let mut layer = build(stage);
    layer.init_world_seed(12345);
    layer.get_ints(x, z, 16, 16)
}

fn main() {
    let path = match std::env::args().nth(1) {
        Some(path) => path,
        None => {
            eprintln!("usage: layer_diff <reference.txt>");
            std::process::exit(2);
        }
    };
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("cannot read {path}: {error}");
            std::process::exit(2);
        }
    };

    let mut cases: Vec<(String, Vec<i32>, Vec<i32>)> = Vec::new();
    for stage in 2u8..=23 {
        cases.push((
            format!("S{stage}"),
            expected(&text, &format!("S{stage}")),
            run(stage, 0, 0),
        ));
    }
    cases.push((
        "S23_NEG".to_string(),
        expected(&text, "S23_NEG"),
        run(23, -20, -12),
    ));
    cases.push((
        "S23_ODD".to_string(),
        expected(&text, "S23_ODD"),
        run(23, 3, 5),
    ));

    let mut total = 0usize;
    let mut mismatches = 0usize;
    let mut failed = false;

    for (name, want, got) in &cases {
        if want.len() != got.len() {
            println!(
                "{name:<7} SKIP  reference {} values, this crate {}",
                want.len(),
                got.len()
            );
            failed = true;
            continue;
        }
        let count = want.iter().zip(got).filter(|(a, b)| a != b).count();
        total += want.len();
        mismatches += count;
        if count == 0 {
            println!("{name:<7} OK    {:>4} cells identical", want.len());
        } else {
            failed = true;
            println!("{name:<7} FAIL  {count} of {} cells differ", want.len());
            if let Some((index, (a, b))) = want
                .iter()
                .zip(got)
                .enumerate()
                .find(|(_, (a, b))| a != b)
            {
                println!("        first at {index}: 1.8.9 {a}, this crate {b}");
            }
        }
    }

    println!();
    println!("mismatched cells: {mismatches} of {total}");
    if failed || mismatches > 0 {
        std::process::exit(1);
    }
}

fn expected(text: &str, tag: &str) -> Vec<i32> {
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        if parts.next() == Some(tag) {
            return parts.filter_map(|p| p.parse().ok()).collect();
        }
    }
    Vec::new()
}
