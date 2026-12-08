//! Regression pins for the river branch, taken from the vanilla probe dumps in
//! `.local/mc189/probe/river_zoom.txt` (`RiverZoomProbe.java`).
//!
//! These values come from 1.8.9 itself, not from this crate, so they catch a
//! change in the layer RNG, in `RiverInit`'s bound, or in `Zoom`'s two-way picks.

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

/// `GenLayerRiverInit` at (-52, -8), a 3x3 block a little inside the probe window.
#[test]
fn river_init_matches_vanilla() {
    let mut layer: Box<dyn LayerSource> = Box::new(RiverInit::new(100, land()));
    layer.init_world_seed(12345);
    assert_eq!(
        layer.get_ints(-51, -7, 3, 3),
        vec![188693, 60061, 38306, 139654, 262793, 72827, 138423, 275252, 112250]
    );
}

/// One zoom above `RiverInit`, at (-104, -16).
#[test]
fn river_zoom_matches_vanilla() {
    let mut layer: Box<dyn LayerSource> = Box::new(Zoom::new(
        1000,
        RiverInit::new(100, land()),
    ));
    layer.init_world_seed(12345);
    assert_eq!(
        layer.get_ints(-102, -14, 3, 3),
        vec![188693, 188693, 60061, 139654, 139654, 60061, 139654, 262793, 262793]
    );
}
