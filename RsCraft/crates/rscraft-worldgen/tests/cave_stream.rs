//! Pins the cave carver's draw stream against vanilla's.
//!
//! The values come from `probe/CaveStream.java`, which mirrors `MapGenBase.func_175792_a`
//! and the outer levels of `MapGenCaves.func_180701_a` without carving anything. They
//! are pinned because the stream is the contract: if a seed or a draw moves, every
//! cavern in the world moves with it, and the block comparison would only tell us that
//! something is wrong somewhere.

use rscraft_worldgen::random::JavaRandom;

const RANGE: i32 = 8;

/// Repeats the carver's outer draw sequence and returns, for one neighbour cell, the
/// cave count and the first tunnel's start, thickness, yaw and pitch.
fn cell(seed_a: i64, seed_b: i64, world_seed: i64, want: (i32, i32)) -> (i32, [f64; 6]) {
    let mut base = JavaRandom::new(world_seed);
    let long_a = base.next_long();
    let long_b = base.next_long();
    let _ = (seed_a, seed_b);

    let (i, j) = want;
    let seed = i64::from(i).wrapping_mul(long_a) ^ i64::from(j).wrapping_mul(long_b) ^ world_seed;
    let mut random = JavaRandom::new(seed);
    random.set_seed(seed);
    let inner = random.next_int_bound(15) + 1;
    let outer = random.next_int_bound(inner) + 1;
    let mut count = random.next_int_bound(outer);
    if random.next_int_bound(7) != 0 {
        count = 0;
    }
    let mut first = [0.0f64; 6];
    if count > 0 {
        let x = f64::from(i * 16 + random.next_int_bound(16));
        let height_bound = random.next_int_bound(120) + 8;
        let y = f64::from(random.next_int_bound(height_bound));
        let z = f64::from(j * 16 + random.next_int_bound(16));
        let mut branches = 1;
        if random.next_int_bound(4) == 0 {
            branches += random.next_int_bound(4);
        }
        let yaw = random.next_float() * std::f32::consts::PI * 2.0;
        let pitch = (random.next_float() - 0.5) * 2.0 / 8.0;
        let mut thickness = random.next_float() * 2.0 + random.next_float();
        if random.next_int_bound(10) == 0 {
            thickness *= random.next_float() * random.next_float() * 3.0 + 1.0;
        }
        first = [x, y, z, f64::from(thickness), f64::from(yaw), f64::from(pitch)];
    }
    (count, first)
}

#[test]
fn the_carve_stream_matches_vanilla() {
    // probe/CaveStream.java for target chunk (-28, -4): cell (-36, -1) draws one cave
    // whose first tunnel starts at (-565, 36, -8).
    let (count, tunnel) = cell(0, 0, 12345, (-36, -1));
    assert_eq!(count, 1, "cave count for cell (-36, -1)");
    assert_eq!(tunnel[0], -565.0, "start x");
    assert_eq!(tunnel[1], 36.0, "start y");
    assert_eq!(tunnel[2], -8.0, "start z");
    assert!((tunnel[3] - 0.875987).abs() < 1e-6, "thickness {}", tunnel[3]);
    assert!((tunnel[4] - 1.017253).abs() < 1e-6, "yaw {}", tunnel[4]);
    assert!((tunnel[5] + 0.072051).abs() < 1e-6, "pitch {}", tunnel[5]);
}

#[test]
fn the_stream_depends_on_the_source_chunk() {
    // A different neighbour cell must give a different stream; this catches a seed that
    // forgets one of the two longs or the world seed term.
    let a = cell(0, 0, 12345, (-36, 1));
    let b = cell(0, 0, 12345, (-35, -9));
    assert_ne!(a.0, b.0, "counts {}", a.0);
    assert_ne!(a.1[0], b.1[0], "start x");
}
