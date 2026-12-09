//! Prints the ravine carver's per-cell draws, in probe/RavineStream.java's format.

use rscraft_worldgen::random::JavaRandom;

const RANGE: i32 = 8;

fn main() {
    let world_seed = 12345i64;
    let tx: i32 = std::env::args().nth(1).and_then(|v| v.parse().ok()).unwrap_or(-12);
    let tz: i32 = std::env::args().nth(2).and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut base = JavaRandom::new(world_seed);
    let long_a = base.next_long();
    let long_b = base.next_long();
    let mut out = String::new();
    for i in tx - RANGE..=tx + RANGE {
        for j in tz - RANGE..=tz + RANGE {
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
            out.push_str(&format!(
                " R{i},{j},{sx},{sy},{sz},{thickness:.6},{yaw:.6},{pitch:.6},{seed}"
            ));
        }
    }
    println!("RAVINES {tx},{tz}{out}");
}
