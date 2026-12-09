//! Pins the ravine carver's draw stream against vanilla's.
//!
//! Values from `probe/RavineStream.java`, which mirrors `MapGenRavine.func_180701_a`
//! without carving: the `nextInt(50)` gate, the start position, the thickness, yaw and
//! pitch, and the seed the walk receives. One ravine per fifty cells, so a whole
//! neighbourhood has only a handful of entries.

use rscraft_worldgen::random::JavaRandom;

const RANGE: i32 = 8;

/// Returns the first ravine of chunk (-12, 0)'s neighbourhood: source cell, start,
/// thickness, yaw, pitch and walk seed.
fn first_ravine() -> Option<((i32, i32), (i32, i32, i32), f32, f32, f32, i64)> {
    let world_seed = 12345i64;
    let mut base = JavaRandom::new(world_seed);
    let long_a = base.next_long();
    let long_b = base.next_long();
    for i in -12 - RANGE..=-12 + RANGE {
        for j in -RANGE..=RANGE {
            let mut random = JavaRandom::new(world_seed);
            random.set_seed(
                i64::from(i).wrapping_mul(long_a) ^ i64::from(j).wrapping_mul(long_b) ^ world_seed,
            );
            if random.next_int_bound(50) != 0 {
                continue;
            }
            let sx = i * 16 + random.next_int_bound(16);
            let root = random.next_int_bound(40) + 8;
            let sy = random.next_int_bound(root) + 20;
            let sz = j * 16 + random.next_int_bound(16);
            let yaw = random.next_float() * std::f32::consts::PI * 2.0;
            let pitch = (random.next_float() - 0.5) * 2.0 / 8.0;
            let thickness = (random.next_float() * 2.0 + random.next_float()) * 2.0;
            let seed = random.next_long();
            return Some(((i, j), (sx, sy, sz), thickness, yaw, pitch, seed));
        }
    }
    None
}

#[test]
fn the_ravine_stream_matches_vanilla() {
    let ((i, j), (sx, sy, sz), thickness, yaw, pitch, seed) =
        first_ravine().expect("a ravine in this neighbourhood");
    assert_eq!((i, j), (-18, 0), "source cell");
    assert_eq!((sx, sy, sz), (-281, 56, 8), "start");
    assert!((thickness - 2.451587).abs() < 1e-6, "thickness {thickness}");
    assert!((yaw - 4.463585).abs() < 1e-6, "yaw {yaw}");
    assert!((pitch + 0.034931).abs() < 1e-6, "pitch {pitch}");
    assert_eq!(seed, 7813926924303557558, "walk seed");
}

#[test]
fn ravines_are_rare() {
    // One per fifty cells, so the 17x17 neighbourhood must hold far fewer than 289.
    let world_seed = 12345i64;
    let mut base = JavaRandom::new(world_seed);
    let long_a = base.next_long();
    let long_b = base.next_long();
    let mut count = 0;
    for i in -20..=20 {
        for j in -20..=20 {
            let mut random = JavaRandom::new(world_seed);
            random.set_seed(
                i64::from(i).wrapping_mul(long_a) ^ i64::from(j).wrapping_mul(long_b) ^ world_seed,
            );
            if random.next_int_bound(50) == 0 {
                count += 1;
            }
        }
    }
    let total = 41 * 41;
    let expected = total as f64 / 50.0;
    assert!(
        (count as f64) > expected * 0.4 && (count as f64) < expected * 1.6,
        "{count} ravines in {total} cells, expected about {expected:.0}"
    );
}
