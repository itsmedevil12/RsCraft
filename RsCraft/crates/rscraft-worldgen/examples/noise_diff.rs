//! Compares this crate's noise against 1.8.9's own, bit for bit.
//!
//! The reference file comes from running the real classes in a JVM and printing
//! `Double.doubleToLongBits` for every value, so a result is either exactly
//! right or wrong — there is no tolerance to hide in.
//!
//! ```text
//! cargo run -p rscraft-worldgen --example noise_diff -- <reference.txt>
//! ```

use rscraft_worldgen::noise::{Improved, Octaves};
use rscraft_worldgen::random::JavaRandom;

struct Case {
    name: &'static str,
    note: &'static str,
    expected: Vec<u64>,
    actual: Vec<u64>,
}

fn bits(values: &[f64]) -> Vec<u64> {
    values.iter().map(|v| v.to_bits()).collect()
}

fn main() {
    let path = match std::env::args().nth(1) {
        Some(path) => path,
        None => {
            eprintln!("usage: noise_diff <reference.txt>");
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

    let mut cases = Vec::new();

    // One generator, unit scales.
    let mut random = JavaRandom::new(12345);
    let generator = Improved::new(&mut random);
    let mut out = vec![0.0; 3 * 4 * 5];
    generator.fill(&mut out, 0.5, 1.25, 2.75, 3, 4, 5, 1.0, 1.0, 1.0, 1.0);
    cases.push(Case {
        name: "IMP",
        note: "one generator, unit scales",
        expected: expected(&text, "IMP"),
        actual: bits(&out),
    });

    // One generator with scales and a non-unit amplitude.
    let mut random = JavaRandom::new(12345);
    let generator = Improved::new(&mut random);
    let mut scaled = vec![0.0; 2 * 2 * 2];
    generator.fill(&mut scaled, -0.25, 3.5, 0.125, 2, 2, 2, 0.5, 1.5, 0.25, 0.75);
    cases.push(Case {
        name: "SCALED",
        note: "scales and amplitude, i.e. the 1/amplitude rule",
        expected: expected(&text, "SCALED"),
        actual: bits(&scaled),
    });

    // 16 octaves, the shape the terrain density grid uses.
    let mut random = JavaRandom::new(12345);
    let octaves = Octaves::new(&mut random, 16);
    let mut grid = vec![0.0; 5 * 33 * 5];
    octaves.fill(&mut grid, 0, 0, 0, 5, 33, 5, 1.0, 1.0, 1.0);
    cases.push(Case {
        name: "OCT16",
        note: "16 octaves, the terrain grid shape",
        expected: expected(&text, "OCT16"),
        actual: bits(&grid),
    });

    // One octave whose y step is below 1, so lattice cells repeat and the
    // cached x-lerps go stale.
    let mut random = JavaRandom::new(2024);
    let single = Octaves::new(&mut random, 1);
    let mut y_scale = vec![0.0; 8];
    single.fill(&mut y_scale, 0, 0, 0, 1, 8, 1, 1.0, 0.45, 1.0);
    cases.push(Case {
        name: "YSCALE",
        note: "one octave, y step 0.45: repeated lattice cells",
        expected: expected(&text, "YSCALE"),
        actual: bits(&y_scale),
    });

    // The same shape with a unit y step, where no cell repeats.
    let mut random = JavaRandom::new(2024);
    let single = Octaves::new(&mut random, 1);
    let mut y_unit = vec![0.0; 8];
    single.fill(&mut y_unit, 0, 0, 0, 1, 8, 1, 1.0, 1.0, 1.0);
    cases.push(Case {
        name: "YUNIT",
        note: "one octave, unit y step: no repeats",
        expected: expected(&text, "YUNIT"),
        actual: bits(&y_unit),
    });

    // Four octaves, negative origin, unequal scales.
    let mut random = JavaRandom::new(777);
    let small = Octaves::new(&mut random, 4);
    let mut small_grid = vec![0.0; 2 * 3 * 2];
    small.fill(&mut small_grid, -3, 2, 7, 2, 3, 2, 0.5, 1.5, 0.25);
    cases.push(Case {
        name: "SMALL",
        note: "4 octaves, negative origin, unequal scales",
        expected: expected(&text, "SMALL"),
        actual: bits(&small_grid),
    });

    let mut total_values = 0usize;
    let mut total_mismatches = 0usize;
    let mut failed = false;

    for case in &cases {
        if case.expected.len() != case.actual.len() {
            println!(
                "{:<7} SKIP  reference has {} values, this run made {} ({})",
                case.name,
                case.expected.len(),
                case.actual.len(),
                case.note
            );
            failed = true;
            continue;
        }
        let mismatches = case
            .expected
            .iter()
            .zip(&case.actual)
            .filter(|(a, b)| a != b)
            .count();
        total_values += case.expected.len();
        total_mismatches += mismatches;
        if mismatches == 0 {
            println!(
                "{:<7} OK    {:>3} values identical ({})",
                case.name,
                case.expected.len(),
                case.note
            );
        } else {
            failed = true;
            println!(
                "{:<7} FAIL  {:>3} of {:>3} differ ({})",
                case.name,
                mismatches,
                case.expected.len(),
                case.note
            );
            if let Some((index, (want, got))) = case
                .expected
                .iter()
                .zip(&case.actual)
                .enumerate()
                .find(|(_, (a, b))| a != b)
            {
                println!(
                    "        first at {index}: 1.8.9 {} ({:e}), this crate {} ({:e})",
                    want,
                    f64::from_bits(*want),
                    got,
                    f64::from_bits(*got)
                );
            }
        }
    }

    println!();
    println!("mismatched values: {total_mismatches} of {total_values}");
    if failed || total_mismatches > 0 {
        std::process::exit(1);
    }
}

fn expected(text: &str, tag: &str) -> Vec<u64> {
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        if parts.next() == Some(tag) {
            // Java printed signed longs; the bits are what matter.
            return parts
                .filter_map(|p| p.parse::<i64>().ok())
                .map(|v| v as u64)
                .collect();
        }
    }
    Vec::new()
}
