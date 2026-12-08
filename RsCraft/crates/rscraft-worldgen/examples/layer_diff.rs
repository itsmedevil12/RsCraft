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
    BiomeEdge, BiomeLayer, Hills, RareBiome, RemoveTooMuchOcean, RiverInit, Shore, Smooth,
    River, RiverMix, VoronoiZoom, Zoom,
};

/// Builds the stack up to `stage`, mirroring `GenLayer.func_180781_a`.
/// Builds the land chain up to stage 18 (`DeepOcean`).
///
/// Called twice when the river branch is needed: `Box<dyn LayerSource>` is not
/// cloneable, and rebuilding is equivalent because every layer is deterministic
/// given the world seed.
/// Builds the land chain up to `upto` (1..=18), the `DeepOcean` output being 18.
///
/// Called twice when the river branch is needed: `Box<dyn LayerSource>` is not
/// cloneable, and rebuilding is equivalent because every layer is deterministic
/// given the world seed.
fn build_land(upto: u8) -> Box<dyn LayerSource> {
    let mut layer: Box<dyn LayerSource> = Box::new(Island::new(1));
    if upto >= 2 {
        layer = Box::new(Zoom::fuzzy(2000, layer));
    }
    if upto >= 3 {
        layer = Box::new(AddIsland::new(1, layer));
    }
    if upto >= 4 {
        layer = Box::new(Zoom::new(2001, layer));
    }
    if upto >= 5 {
        layer = Box::new(AddIsland::new(2, layer));
    }
    if upto >= 6 {
        layer = Box::new(AddIsland::new(50, layer));
    }
    if upto >= 7 {
        layer = Box::new(AddIsland::new(70, layer));
    }
    if upto >= 8 {
        layer = Box::new(RemoveTooMuchOcean::new(2, layer));
    }
    if upto >= 9 {
        layer = Box::new(AddSnow::new(2, layer));
    }
    if upto >= 10 {
        layer = Box::new(AddIsland::new(3, layer));
    }
    if upto >= 11 {
        layer = Box::new(Edge::new(2, layer, EdgeMode::CoolWarm));
    }
    if upto >= 12 {
        layer = Box::new(Edge::new(2, layer, EdgeMode::HeatIce));
    }
    if upto >= 13 {
        layer = Box::new(Edge::new(3, layer, EdgeMode::Special));
    }
    if upto >= 14 {
        layer = Box::new(Zoom::new(2002, layer));
    }
    if upto >= 15 {
        layer = Box::new(Zoom::new(2003, layer));
    }
    if upto >= 16 {
        layer = Box::new(AddIsland::new(4, layer));
    }
    if upto >= 17 {
        layer = Box::new(AddMushroomIsland::new(5, layer));
    }
    if upto >= 18 {
        layer = Box::new(DeepOcean::new(4, layer));
    }
    layer
}

fn build(stage: u8) -> Box<dyn LayerSource> {
    let mut layer = build_land(stage.min(18));
    // `GenLayerZoom.func_75915_a(1000, parent, 0)` applies zero zooms, so stage 19
    // is the identity: layer 18's output feeds RiverInit directly.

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
    if stage >= 24 {
        let mut river: Box<dyn LayerSource> = Box::new(RiverInit::new(100, build_land(18)));
        river = Box::new(Zoom::new(1000, river));
        river = Box::new(Zoom::new(1001, river));
        layer = Box::new(Hills::new(1000, layer, river));
    }
    if stage >= 25 {
        layer = Box::new(RareBiome::new(1001, layer));
    }
    if stage >= 26 {
        layer = Box::new(Zoom::new(1000, layer));
        layer = Box::new(AddIsland::new(3, layer));
    }
    if stage >= 27 {
        layer = Box::new(Zoom::new(1001, layer));
        layer = Box::new(Shore::new(1000, layer));
    }
    if stage >= 28 {
        layer = Box::new(Zoom::new(1002, layer));
    }
    if stage >= 29 {
        layer = Box::new(Zoom::new(1003, layer));
    }
    if stage >= 30 {
        layer = Box::new(Smooth::new(1000, layer));
    }
    if stage >= 31 {
        let mut river: Box<dyn LayerSource> = Box::new(RiverInit::new(100, build_land(18)));
        river = Box::new(Zoom::new(1000, river));
        river = Box::new(Zoom::new(1001, river));
        river = Box::new(River::new(1, river));
        river = Box::new(Smooth::new(1000, river));
        layer = Box::new(RiverMix::new(100, layer, river));
    }
    if stage >= 32 {
        layer = Box::new(VoronoiZoom::new(10, layer));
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
    for stage in 2u8..=32 {
        cases.push((
            format!("S{stage}"),
            expected(&text, &format!("S{stage}")),
            run(stage, 0, 0),
        ));
    }
    for stage in 2u8..=32 {
        cases.push((
            format!("R{stage}"),
            expected(&text, &format!("R{stage}")),
            run(stage, -430, -60),
        ));
    }
    cases.push((
        "S31_P".to_string(),
        expected(&text, "S31_P"),
        {
            let mut layer = build(31);
            layer.init_world_seed(12345);
            layer.get_ints(-1, -1, 6, 6)
        },
    ));
    cases.push((
        "S32_NEG".to_string(),
        expected(&text, "S32_NEG"),
        run(32, -20, -12),
    ));
    cases.push((
        "S32_ODD".to_string(),
        expected(&text, "S32_ODD"),
        run(32, 3, 5),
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
            // Listing the positions makes a systematic offset obvious: a bad
            // corner pick or a shifted crop lands in a fixed residue class.
            let shown: Vec<String> = want
                .iter()
                .zip(got)
                .enumerate()
                .filter(|(_, (a, b))| a != b)
                .take(12)
                .map(|(index, (a, b))| format!("{}:{}->{}", index / 16, index % 16, format!("{a}/{b}")))
                .collect();
            println!("        row:col a/b  {}", shown.join(" "));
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
