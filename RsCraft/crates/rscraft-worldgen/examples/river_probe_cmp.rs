use rscraft_worldgen::layer::{
    AddIsland, AddMushroomIsland, AddSnow, DeepOcean, Edge, EdgeMode, Island, LayerSource,
    RemoveTooMuchOcean, RiverInit, Zoom,
};

fn land() -> Box<dyn LayerSource> {
    let mut l: Box<dyn LayerSource> = Box::new(Island::new(1));
    l = Box::new(Zoom::fuzzy(2000, l));
    l = Box::new(AddIsland::new(1, l));
    l = Box::new(Zoom::new(2001, l));
    l = Box::new(AddIsland::new(2, l));
    l = Box::new(AddIsland::new(50, l));
    l = Box::new(AddIsland::new(70, l));
    l = Box::new(RemoveTooMuchOcean::new(2, l));
    l = Box::new(AddSnow::new(2, l));
    l = Box::new(AddIsland::new(3, l));
    l = Box::new(Edge::new(2, l, EdgeMode::CoolWarm));
    l = Box::new(Edge::new(2, l, EdgeMode::HeatIce));
    l = Box::new(Edge::new(3, l, EdgeMode::Special));
    l = Box::new(Zoom::new(2002, l));
    l = Box::new(Zoom::new(2003, l));
    l = Box::new(AddIsland::new(4, l));
    l = Box::new(AddMushroomIsland::new(5, l));
    l = Box::new(DeepOcean::new(4, l));
    l
}

fn check(tag: &str, want_text: &str, got: &[i32]) {
    let want: Vec<i32> = want_text
        .lines()
        .find(|l| l.starts_with(tag))
        .unwrap()
        .split_whitespace()
        .skip(1)
        .map(|s| s.parse().unwrap())
        .collect();
    assert_eq!(want.len(), got.len());
    let diffs: Vec<_> = want
        .iter()
        .zip(got)
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .collect();
    if diffs.is_empty() {
        println!("{tag:<16} OK ({} cells)", got.len());
    } else {
        println!("{tag:<16} FAIL {} of {}", diffs.len(), got.len());
        for (i, (a, b)) in diffs.iter().take(6) {
            println!("  idx {i}: vanilla {a}, mine {b}");
        }
    }
}

fn main() {
    let text = std::fs::read_to_string(".local/mc189/probe/river_zoom.txt").unwrap();

    let mut r0: Box<dyn LayerSource> = Box::new(RiverInit::new(100, land()));
    r0.init_world_seed(12345);
    let mut r1: Box<dyn LayerSource> = Box::new(Zoom::new(1000, RiverInit::new(100, land())));
    r1.init_world_seed(12345);
    let mut r2: Box<dyn LayerSource> = Box::new(Zoom::new(
        1001,
        Zoom::new(1000, RiverInit::new(100, land())),
    ));
    r2.init_world_seed(12345);

    check("RIVER_INIT_W0", &text, &r0.get_ints(-52, -8, 7, 7));
    check("RIVER_ZOOM1_W0", &text, &r1.get_ints(-104, -16, 10, 10));
    check("RIVER_ZOOM2_W0", &text, &r2.get_ints(-208, -32, 16, 16));

    check("RIVER_INIT_W1", &text, &r0.get_ints(-112, 28, 7, 7));
    check("RIVER_ZOOM1_W1", &text, &r1.get_ints(-224, 56, 10, 10));
    check("RIVER_ZOOM2_W1", &text, &r2.get_ints(-448, 112, 16, 16));
}
