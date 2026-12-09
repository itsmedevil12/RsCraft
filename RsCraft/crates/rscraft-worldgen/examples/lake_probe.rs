//! Prints the lake draws from the populate random, in probe/PopulateLakes.java's format.

use rscraft_worldgen::random::JavaRandom;
use rscraft_worldgen::ravines_gen::populate_seed;

fn main() {
    for (x, z) in [(0i32, 0i32), (-28, 9), (3, -7)] {
        let mut random = JavaRandom::new(populate_seed(12345, x, z));
        let n1 = random.next_int_bound(16) + 8;
        let n2 = random.next_int_bound(256);
        let n3 = random.next_int_bound(16) + 8;
        let bound = random.next_int_bound(128) + 8;
        let n4 = random.next_int_bound(bound) + 8;
        let n5 = random.next_int_bound(16) + 8;
        println!("LAKES {x} {z} {n1} {n2} {n3} {n4} {n5}");
    }
}
