//! Runs this crate's `VoronoiZoom` against the same fixed 6x6 parent grid the Java
//! probe uses, so a difference isolates the Voronoi arithmetic from the layers
//! underneath it.
//!
//! ```text
//! cargo run -p rscraft-worldgen --example voronoi_only
//! ```

use rscraft_worldgen::layer::{LayerSource, VoronoiZoom};

/// Each cell carries its own index, so the output shows which parent cell won.
const GRID: [i32; 36] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25,
    26, 27, 28, 29, 30, 31, 32, 33, 34, 35,
];

struct Fixed;

impl LayerSource for Fixed {
    fn init_world_seed(&mut self, _seed: i64) {}

    fn get_ints(&mut self, _x: i32, _z: i32, width: i32, height: i32) -> Vec<i32> {
        let mut out = vec![0i32; (width * height) as usize];
        let copy = out.len().min(GRID.len());
        out[..copy].copy_from_slice(&GRID[..copy]);
        out
    }
}

fn main() {
    let mut layer = VoronoiZoom::new(10, Fixed);
    layer.init_world_seed(12345);
    let values = layer.get_ints(0, 0, 16, 16);
    let mut line = String::from("VORONOI");
    for value in values {
        line.push(' ');
        line.push_str(&value.to_string());
    }
    println!("{line}");
}
