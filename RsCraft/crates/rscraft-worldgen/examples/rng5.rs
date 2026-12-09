//! Prints next_int_bound(5) draws, for comparing with Java's nextInt(5).

use rscraft_worldgen::random::JavaRandom;

fn main() {
    let mut random = JavaRandom::new(12345);
    let values: Vec<i32> = (0..10).map(|_| random.next_int_bound(5)).collect();
    println!("bound5 {values:?}");
    let mut random = JavaRandom::new(12345);
    let plain: Vec<i32> = (0..10).map(|_| random.next_int()).collect();
    println!("plain  {plain:?}");
}
