//! Prints the cave carver's per-chunk draws, in the same format as probe/CaveStream.java.

use rscraft_worldgen::random::JavaRandom;

const RANGE: i32 = 8;

fn main() {
    let world_seed = 12345i64;
    let target_x: i32 = std::env::args().nth(1).and_then(|v| v.parse().ok()).unwrap_or(-28);
    let target_z: i32 = std::env::args().nth(2).and_then(|v| v.parse().ok()).unwrap_or(-4);

    let mut base = JavaRandom::new(world_seed);
    let long_a = base.next_long();
    let long_b = base.next_long();

    let mut cells = String::new();
    let mut caves = String::new();
    for i in target_x - RANGE..=target_x + RANGE {
        for j in target_z - RANGE..=target_z + RANGE {
            let seed = i64::from(i) * long_a ^ i64::from(j) * long_b ^ world_seed;
            let mut random = JavaRandom::new(seed);
            random.set_seed(seed);
            let inner = random.next_int_bound(15) + 1;
            let outer = random.next_int_bound(inner) + 1;
            let mut count = random.next_int_bound(outer);
            if random.next_int_bound(7) != 0 {
                count = 0;
            }
            cells.push_str(&format!(" {i}:{j}:{count}"));
            for c in 0..count {
                let x = f64::from(i * 16 + random.next_int_bound(16));
                let bound = random.next_int_bound(120) + 8;
                let y = f64::from(random.next_int_bound(bound));
                let z = f64::from(j * 16 + random.next_int_bound(16));
                let mut branches = 1;
                if random.next_int_bound(4) == 0 {
                    let thickness = 1.0 + random.next_float() * 6.0;
                    caves.push_str(&format!(
                        " R{i},{j},{c},{x:.6},{y:.6},{z:.6},{thickness:.6}"
                    ));
                    branches += random.next_int_bound(4);
                }
                for b in 0..branches {
                    let yaw = random.next_float() * std::f32::consts::PI * 2.0;
                    let pitch = (random.next_float() - 0.5) * 2.0 / 8.0;
                    let mut thickness = random.next_float() * 2.0 + random.next_float();
                    if random.next_int_bound(10) == 0 {
                        thickness *= random.next_float() * random.next_float() * 3.0 + 1.0;
                    }
                    caves.push_str(&format!(
                        " T{i},{j},{c},{b},{x:.6},{y:.6},{z:.6},{thickness:.6},{yaw:.6},{pitch:.6}"
                    ));
                }
            }
        }
    }
    println!("CELLS {target_x},{target_z}{cells}");
    println!("CAVES {target_x},{target_z}{caves}");
}
