//! Prints the populate seed for a few chunks, to compare with a Java probe.

use rscraft_worldgen::ravines_gen::populate_seed;

fn main() {
    for (x, z) in [(0, 0), (-28, 9), (3, -7), (1000, -1000)] {
        println!("POPSEED {x} {z} {}", populate_seed(12345, x, z));
    }
}
