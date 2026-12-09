//! Compares the simplex perlin against vanilla's, for every value vanilla produced.
//!
//! `probe/SimplexProbe.java` creates the noise generators in the same order and from
//! the same `Random` as `ChunkProviderGenerate`'s constructor, then dumps the 16x16
//! surface-depth perlin for a few chunks. This walks the same ground and reports the
//! first value that differs, because a perlin that is merely close is useless: the
//! surface depth is truncated to an integer later on.
//!
//! cargo run -q --release -p rscraft-worldgen --example perlin_diff -- .local/mc189/probe/perlin.txt

use rscraft_worldgen::noise::Octaves;
use rscraft_worldgen::random::JavaRandom;
use rscraft_worldgen::simplex::Perlin;

fn main() {
    let path = std::env::args().nth(1).unwrap_or_default();
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| {
        eprintln!("cannot read {path}: {error}");
        std::process::exit(2);
    });

    // The generators are constructed in ChunkProviderGenerate's order, because each
    // one advances the shared Random.
    let mut random = JavaRandom::new(12345);
    let _main_a = Octaves::new(&mut random, 16);
    let _main_b = Octaves::new(&mut random, 16);
    let _pirate = Octaves::new(&mut random, 8);
    let perlin = Perlin::new(&mut random, 4);
    let _depth = Octaves::new(&mut random, 10);
    let _limit = Octaves::new(&mut random, 16);
    let _other = Octaves::new(&mut random, 8);

    let mut cases = 0usize;
    let mut compared = 0usize;
    let mut differing = 0usize;
    let mut first: Option<(String, usize, f64, f64)> = None;

    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let Some(tag) = parts.next() else { continue };
        let Some(key) = tag.strip_prefix("PERLIN_") else {
            continue;
        };
        let mut coords = key.split('_');
        let chunk_x: i32 = coords.next().unwrap().parse().unwrap();
        let chunk_z: i32 = coords.next().unwrap().parse().unwrap();
        let expected: Vec<f64> = parts.map(|v| v.parse().unwrap()).collect();

        let mut mine = vec![0.0f64; 16 * 16];
        perlin.fill(
            &mut mine,
            f64::from(chunk_x * 16),
            f64::from(chunk_z * 16),
            16,
            16,
            0.03125 * 2.0,
            0.03125 * 2.0,
            1.0,
        );

        cases += 1;
        for (index, (a, b)) in expected.iter().zip(mine.iter()).enumerate() {
            compared += 1;
            if a != b {
                differing += 1;
                if first.is_none() {
                    first = Some((key.to_string(), index, *a, *b));
                }
            }
        }
    }

    match first {
        None => println!("all {compared} values match across {cases} chunks"),
        Some((key, index, vanilla, mine)) => {
            println!(
                "{differing} of {compared} values differ across {cases} chunks; first is \
                 {key} index {index}: vanilla {vanilla:.17} mine {mine:.17}"
            );
        }
    }
}
