//! Compares this crate's biome layers against 1.8.9's own classes.
//!
//! ```text
//! cargo run -p rscraft-worldgen --example layer_diff -- <reference.txt>
//! ```
//!
//! Exits non-zero on any difference, so it can gate the layer stack as it is
//! built up one class at a time.

use rscraft_worldgen::layer::{Island, LayerSource, Zoom};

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

    let mut cases: Vec<(&str, Vec<i32>, Vec<i32>)> = Vec::new();

    let mut island = Island::new(1);
    island.init_world_seed(12345);
    cases.push(("ISLAND_0", expected(&text, "ISLAND_0"), island.get_ints(0, 0, 16, 16)));

    let mut island = Island::new(1);
    island.init_world_seed(12345);
    cases.push((
        "ISLAND_NEG",
        expected(&text, "ISLAND_NEG"),
        island.get_ints(-8, -8, 16, 16),
    ));

    let mut zoom = Zoom::new(2001, Island::new(1));
    zoom.init_world_seed(12345);
    cases.push(("ZOOM", expected(&text, "ZOOM"), zoom.get_ints(0, 0, 16, 16)));

    let mut zoom = Zoom::new(2001, Island::new(1));
    zoom.init_world_seed(12345);
    cases.push((
        "ZOOM_OFF",
        expected(&text, "ZOOM_OFF"),
        zoom.get_ints(3, 5, 16, 16),
    ));

    let mut total = 0usize;
    let mut mismatches = 0usize;
    let mut failed = false;

    for (name, want, got) in &cases {
        if want.len() != got.len() {
            println!(
                "{:<11} SKIP  reference {} values, this crate {}",
                name,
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
            println!("{:<11} OK    {:>4} cells identical", name, want.len());
        } else {
            failed = true;
            println!("{:<11} FAIL  {count} of {} cells differ", name, want.len());
            if let Some((index, (a, b))) = want
                .iter()
                .zip(got)
                .enumerate()
                .find(|(_, (a, b))| a != b)
            {
                println!("            first at {index}: 1.8.9 {a}, this crate {b}");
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
