//! Prints the single-sample simplex at the points vanilla was probed at.

use rscraft_worldgen::noise::Octaves;
use rscraft_worldgen::random::JavaRandom;
use rscraft_worldgen::simplex::Simplex;

fn main() {
    let mut random = JavaRandom::new(12345);
    let _a = Octaves::new(&mut random, 16);
    let _b = Octaves::new(&mut random, 16);
    let _c = Octaves::new(&mut random, 8);
    let simplex = Simplex::new(&mut random);
    let (b, c, d) = simplex.offsets();
    println!("offsets b {b:.6} c {c:.6} d {d:.6}");
    for (x, z) in [(0.0, 0.0), (0.5, 0.5), (10.0, 4.0), (-3.25, 7.75), (100.0, -50.0)] {
        println!("{x} {z} {:.17}", simplex.sample(x, z));
    }
}
