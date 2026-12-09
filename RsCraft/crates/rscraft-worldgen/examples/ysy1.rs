//! Checks the `sy == 1` octave path against vanilla's values for one octave.

use rscraft_worldgen::noise::Octaves;
use rscraft_worldgen::random::JavaRandom;

fn main() {
    let mut random = JavaRandom::new(12345);
    let stack = Octaves::new(&mut random, 1);
    let mut out = vec![0.0f64; 25];
    stack.fill(&mut out, 0, 10, 0, 5, 1, 5, 200.0, 1.0, 200.0);
    println!("crate   head {:.17} mid {:.17}", out[0], out[12]);
    println!(
        "vanilla head {:.17} mid {:.17}",
        -0.09308558182719824f64, -0.25975489001534496f64
    );
    println!("match head {}", out[0] == -0.09308558182719824);
}
