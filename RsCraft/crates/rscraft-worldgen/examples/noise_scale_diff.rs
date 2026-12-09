//! Compares the crate's octave stack against vanilla at terrain scale, per octave
//! count, so the first differing octave is visible rather than guessed.
//!
//! ```text
//! cargo run -q --release -p rscraft-worldgen --example noise_scale_diff -- <ref.txt>
//! ```

use rscraft_worldgen::noise::Octaves;
use rscraft_worldgen::random::JavaRandom;

const ORIGINS: [(i32, i32); 6] = [(0, 0), (-52, -8), (2740, 684), (-5480, -1368), (100_000, 400_000), (-1_000_000, 1_234_567)];
const OCTAVES: [usize; 6] = [1, 2, 3, 4, 8, 16];

fn main() {
    let path = std::env::args().nth(1).unwrap_or_default();
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| {
        eprintln!("cannot read {path}: {error}");
        std::process::exit(2);
    });

    let coord = 684.412f64;
    let divided = 684.412f64 / 80.0;
    let mut worst: Option<(String, usize, f64, f64)> = None;
    let mut failures = 0usize;
    let mut total = 0usize;

    for (ox, oz) in ORIGINS {
        for octaves in OCTAVES {
            for (tag, scale) in [("COORD", coord), ("DIV", divided)] {
                let key = format!("{tag}_x{ox}_z{oz}_{octaves}");
                let want = match text.lines().find(|line| line.starts_with(&format!("{key} "))) {
                    Some(line) => line,
                    None => continue,
                };
                let want_sum: f64 = field(want, "sum");

                let mut random = JavaRandom::new(12345);
                let stack = Octaves::new(&mut random, octaves);
                let mut out = vec![0.0f64; 5 * 33 * 5];
                stack.fill(&mut out, ox, 0, oz, 5, 33, 5, scale, scale, scale);
                let got_sum: f64 = out.iter().sum();

                total += 1;
                let matches = (want_sum - got_sum).abs() < 1e-6;
                if !matches {
                    failures += 1;
                    println!(
                        "{key:<26} {:<6} vanilla {want_sum:>20} crate {got_sum:>20}",
                        if matches { "ok" } else { "FAIL" }
                    );
                    if worst.is_none() {
                        worst = Some((key, octaves, want_sum, got_sum));
                    }
                }
            }
        }
    }

    // The depth-noise shape: 5x1x5 at y = 10, scales (200, 1.0, 200).
    for (ox, oz, label) in [(0, 0, "DEPTH_x0_z0"), (-52, -8, "DEPTH_xm52_zm8")] {
        for octaves in [1usize, 2, 3, 4, 8, 16] {
            let key = format!("{label}_{octaves}");
            let want = match text.lines().find(|line| line.starts_with(&format!("{key} "))) {
                Some(line) => field(line, "sum"),
                None => continue,
            };
            let mut random = JavaRandom::new(12345);
            let stack = Octaves::new(&mut random, octaves);
            let mut out = vec![0.0f64; 25];
            stack.fill(&mut out, ox, 10, oz, 5, 1, 5, 200.0, 1.0, 200.0);
            let got: f64 = out.iter().sum();
            total += 1;
            let ok = (want - got).abs() < 1e-6;
            if !ok {
                failures += 1;
                println!("{key:<26} {:<6} vanilla {want:>20} crate {got:>20}", "FAIL");
                if worst.is_none() {
                    worst = Some((key, octaves, want, got));
                }
            }
        }
    }

    println!();
    match worst {
        None => println!("all {total} cases match"),
        Some((key, octaves, want, got)) => println!(
            "first differing: {key} ({octaves} octaves) vanilla {want} crate {got}; {failures} of {total} cases differ"
        ),
    }
    if failures > 0 {
        std::process::exit(1);
    }
}

fn field(line: &str, name: &str) -> f64 {
    let parts: Vec<&str> = line.split_whitespace().collect();
    let index = parts
        .iter()
        .position(|part| *part == name)
        .unwrap_or_else(|| panic!("no {name} in {line}"));
    parts[index + 1].parse().unwrap_or_else(|_| panic!("bad number in {line}"))
}
