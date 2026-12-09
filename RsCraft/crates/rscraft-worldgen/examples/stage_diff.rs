//! Compares every layer of this crate's chain against vanilla's real assembly,
//! starting from the first, and prints the first layer that differs.
//!
//! ```text
//! cargo run -p rscraft-worldgen --example stage_diff -- <stages.txt>
//! ```
//!
//! The reference comes from `.local/mc189/probe/RealChain.java`, which rebuilds
//! `GenLayer.func_180781_a` and keeps every intermediate layer, so a mismatch
//! names the first wrong layer instead of the last one to run.

use rscraft_worldgen::layer::{
    AddIsland, AddMushroomIsland, AddSnow, BiomeEdge, BiomeLayer, DeepOcean, Edge, EdgeMode, Hills,
    Island, LayerSource, RareBiome, RemoveTooMuchOcean, River, RiverInit, RiverMix, Shore, Smooth,
    VoronoiZoom, Zoom,
};

/// Window one: chunk (-13, -2), where the chain wanted 133 and produced 19.
const WINDOWS: [(i32, i32); 4] = [(-208, -32), (-448, 112), (-224, 56), (-112, 28)];

fn land_to(upto: usize) -> Box<dyn LayerSource> {
    let mut l: Box<dyn LayerSource> = Box::new(Island::new(1));
    if upto >= 2 {
        l = Box::new(Zoom::fuzzy(2000, l));
    }
    if upto >= 3 {
        l = Box::new(AddIsland::new(1, l));
    }
    if upto >= 4 {
        l = Box::new(Zoom::new(2001, l));
    }
    if upto >= 5 {
        l = Box::new(AddIsland::new(2, l));
    }
    if upto >= 6 {
        l = Box::new(AddIsland::new(50, l));
    }
    if upto >= 7 {
        l = Box::new(AddIsland::new(70, l));
    }
    if upto >= 8 {
        l = Box::new(RemoveTooMuchOcean::new(2, l));
    }
    if upto >= 9 {
        l = Box::new(AddSnow::new(2, l));
    }
    if upto >= 10 {
        l = Box::new(AddIsland::new(3, l));
    }
    if upto >= 11 {
        l = Box::new(Edge::new(2, l, EdgeMode::CoolWarm));
    }
    if upto >= 12 {
        l = Box::new(Edge::new(2, l, EdgeMode::HeatIce));
    }
    if upto >= 13 {
        l = Box::new(Edge::new(3, l, EdgeMode::Special));
    }
    if upto >= 14 {
        l = Box::new(Zoom::new(2002, l));
    }
    if upto >= 15 {
        l = Box::new(Zoom::new(2003, l));
    }
    if upto >= 16 {
        l = Box::new(AddIsland::new(4, l));
    }
    if upto >= 17 {
        l = Box::new(AddMushroomIsland::new(5, l));
    }
    if upto >= 18 {
        l = Box::new(DeepOcean::new(4, l));
    }
    l
}

/// The river branch that feeds `Hills`.
///
/// Its land parent is the same object the biome chain seeds, so it IS seeded, while
/// the `RiverInit` and zooms above it are never reached by `func_75905_a` and keep a
/// world seed of zero. Building the branch and then seeding it would seed the whole
/// thing, which is the mistake this function exists to avoid.
fn river_for_hills(seed: i64) -> Box<dyn LayerSource> {
    // Vanilla shares one RiverInit between this branch and the mask branch, and the
    // mask path seeds it. So the RiverInit is seeded and the zooms above it are not.
    let mut river: Box<dyn LayerSource> = Box::new(RiverInit::new(100, land_to(18)));
    river.init_world_seed(seed);
    river = Box::new(Zoom::new(1000, river));
    Box::new(Zoom::new(1001, river))
}

fn river_init() -> Box<dyn LayerSource> {
    Box::new(RiverInit::new(100, land_to(18)))
}

/// `GenLayerZoom.func_75915_a(1000, parent, n)`: `n` zooms seeded 1000, 1001, ...
fn zoom_n(parent: Box<dyn LayerSource>, count: usize) -> Box<dyn LayerSource> {
    let mut l = parent;
    for i in 0..count {
        l = Box::new(Zoom::new(1000 + i as i64, l));
    }
    l
}

fn biome_layer() -> Box<dyn LayerSource> {
    Box::new(BiomeLayer::new(200, land_to(18)))
}

fn biome_zoomed() -> Box<dyn LayerSource> {
    zoom_n(biome_layer(), 2)
}

fn biome_edge() -> Box<dyn LayerSource> {
    Box::new(BiomeEdge::new(1000, biome_zoomed()))
}

fn hills() -> Box<dyn LayerSource> {
    Box::new(Hills::new(1000, biome_edge(), river_for_hills(12345)))
}

fn rare() -> Box<dyn LayerSource> {
    Box::new(RareBiome::new(1001, hills()))
}

/// Stages 27 to 30: four zooms, with `AddIsland` after the first and `Shore` after
/// the second.
fn zoom_cascade(zooms: usize) -> Box<dyn LayerSource> {
    let mut l = rare();
    for i in 0..zooms {
        l = Box::new(Zoom::new(1000 + i as i64, l));
        if i == 0 {
            l = Box::new(AddIsland::new(3, l));
        }
        if i == 1 {
            l = Box::new(Shore::new(1000, l));
        }
    }
    l
}

/// Stages 32 to 35: the river mask, two zooms plus four more to reach 1:64.
fn river_smoothed() -> Box<dyn LayerSource> {
    let mut mask = zoom_n(river_init(), 2);
    mask = zoom_n(mask, 4);
    let river: Box<dyn LayerSource> = Box::new(River::new(1, mask));
    Box::new(Smooth::new(1000, river))
}

fn build(stage: usize) -> Box<dyn LayerSource> {
    match stage {
        1..=18 => land_to(stage),
        19 => land_to(18),
        20 => river_init(),
        21 => river_for_hills(12345),
        22 => biome_layer(),
        23 => biome_zoomed(),
        24 => biome_edge(),
        25 => hills(),
        26 => rare(),
        27..=30 => zoom_cascade(stage - 26),
        31 => {
            let s: Box<dyn LayerSource> = Box::new(Smooth::new(1000, zoom_cascade(4)));
            s
        }
        32 => zoom_n(river_init(), 2),
        33 => zoom_n(zoom_n(river_init(), 2), 4),
        34 => Box::new(River::new(1, zoom_n(zoom_n(river_init(), 2), 4))),
        35 => river_smoothed(),
        36 => {
            let s: Box<dyn LayerSource> = Box::new(Smooth::new(1000, zoom_cascade(4)));
            Box::new(RiverMix::new(100, s, river_smoothed()))
        }
        37 => {
            let s: Box<dyn LayerSource> = Box::new(Smooth::new(1000, zoom_cascade(4)));
            let mixed: Box<dyn LayerSource> = Box::new(RiverMix::new(100, s, river_smoothed()));
            Box::new(VoronoiZoom::new(10, mixed))
        }
        _ => panic!("stage {stage} does not exist"),
    }
}

const NAMES: [&str; 37] = [
    "01_island",
    "02_fuzzyzoom",
    "03_addisland1",
    "04_zoom2001",
    "05_addisland2",
    "06_addisland50",
    "07_addisland70",
    "08_removeocean",
    "09_addsnow",
    "10_addisland3",
    "11_edge_coolwarm",
    "12_edge_heatice",
    "13_edge_special",
    "14_zoom2002",
    "15_zoom2003",
    "16_addisland4",
    "17_mushroom",
    "18_deepocean",
    "19_identity",
    "20_riverinit",
    "21_river_zoom2",
    "22_biome",
    "23_biome_zoom2",
    "24_biomeedge",
    "25_hills",
    "26_rarebiome",
    "27_zoom1000",
    "28_zoom1001",
    "29_zoom1002",
    "30_zoom1003",
    "31_smooth",
    "32_river_zoom2",
    "33_river_zoom4",
    "34_river",
    "35_river_smooth",
    "36_rivermix",
    "37_voronoi",
];

fn expected(text: &str, tag: &str) -> Vec<i32> {
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix(tag) {
            return rest
                .split_whitespace()
                .map(|v| v.parse().expect("non-numeric value"))
                .collect();
        }
    }
    Vec::new()
}

fn main() {
    let path = match std::env::args().nth(1) {
        Some(path) => path,
        None => {
            eprintln!("usage: stage_diff <stages.txt>");
            std::process::exit(2);
        }
    };
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| {
        eprintln!("cannot read {path}: {error}");
        std::process::exit(2);
    });

    let mut first_failure: Option<usize> = None;
    let mut total = 0usize;
    let mut wrong = 0usize;

    for window in 0..WINDOWS.len() {
        let (x, z) = WINDOWS[window];
        for stage in 1..=NAMES.len() {
            let tag = format!("W{window}_{}", NAMES[stage - 1]);
            let want = expected(&text, &tag);
            if want.is_empty() {
                println!("{tag:<22} MISSING from reference");
                continue;
            }
            let mut layer = build(stage);
            // Stages 20 and 21 are the river branch that feeds Hills, and vanilla
            // never seeds it: GenLayer.func_75905_a seeds only the first parent, and
            // Hills keeps its river input in a second field nothing reaches. The
            // reference dump reflects that, so this must too. The mask branch used by
            // RiverMix (stages 32-35) is seeded, because GenLayerRiverMix overrides
            // func_75905_a to seed both of its parents.
            // Stage 21 is the Hills river branch, which vanilla never seeds from the
            // top: river_for_hills seeds its RiverInit itself and leaves the zooms
            // at world seed 0.
            if stage != 21 {
                layer.init_world_seed(12345);
            }
            let got = layer.get_ints(x, z, 16, 16);
            let diff = want.iter().zip(&got).filter(|(a, b)| a != b).count();
            total += want.len();
            wrong += diff;
            if diff == 0 {
                println!("{tag:<22} OK    {} cells", want.len());
            } else {
                println!("{tag:<22} FAIL  {diff} of {}", want.len());
                if let Some((index, (a, b))) =
                    want.iter().zip(&got).enumerate().find(|(_, (a, b))| a != b)
                {
                    println!("      first at {}: vanilla {a}, this crate {b}", index);
                }
                first_failure.get_or_insert(stage);
            }
        }
    }

    println!();
    match first_failure {
        None => println!("every layer matches: {total} cells"),
        Some(stage) => println!(
            "first differing layer: stage {stage} ({}), {wrong} of {total} cells overall",
            NAMES[stage - 1]
        ),
    }
    if wrong > 0 {
        std::process::exit(1);
    }
}
