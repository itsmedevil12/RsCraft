//! `MapGenRavine`: the ravine carver.
//!
//! Same neighbourhood machinery as the caves (`MapGenBase.func_175792_a`), so this
//! module only holds the ravine's own walk. Three things make it different from a cave:
//!
//! * one ravine per fifty chunks, `nextInt(50) == 0`, and it starts between y 20 and
//!   68 rather than anywhere;
//! * a 256-entry vertical profile is drawn *before* the walk, with a `nextInt(3)` per
//!   entry deciding whether to redraw it, and the carve test scales by that profile;
//! * the tunnel is squashed vertically by a `/6.0` term and by `heightModifier = 3.0`,
//!   which is what gives ravines their wide, shallow shape.

use crate::random::JavaRandom;
use rscraft_world::block::Block;

const ID_STONE: u16 = 1;
const ID_DIRT: u16 = 3;
const ID_GRASS: u16 = 2;
const ID_LAVA: u16 = 10;
const ID_SAND: u16 = 12;
const ID_GRAVEL: u16 = 13;
const ID_SANDSTONE: u16 = 24;
const ID_WATER: u16 = 9;
const ID_FLOWING_WATER: u16 = 8;
const ID_MYCELIUM: u16 = 110;
const ID_HARDENED_CLAY: u16 = 159;
const ID_STAINED_CLAY: u16 = 172;
const ID_SNOW_LAYER: u16 = 78;
const ID_RED_SANDSTONE: u16 = 179;

#[inline]
fn floor(value: f64) -> i32 {
    value.floor() as i32
}

#[inline]
fn sin_f(value: f32) -> f32 {
    f64::from(value).sin() as f32
}

#[inline]
fn cos_f(value: f32) -> f32 {
    f64::from(value).cos() as f32
}

#[inline]
fn index(x: i32, y: i32, z: i32) -> usize {
    ((y as usize) << 8) | ((z as usize) << 4) | (x as usize)
}

/// The blocks a ravine may cut through.
fn replaceable(id: u16) -> bool {
    matches!(
        id,
        ID_STONE
            | ID_GRASS
            | ID_DIRT
            | ID_SAND
            | ID_GRAVEL
            | ID_SANDSTONE
            | ID_SNOW_LAYER
            | ID_MYCELIUM
            | ID_HARDENED_CLAY
            | ID_STAINED_CLAY
            | ID_RED_SANDSTONE
    )
}

struct Carve<'a> {
    blocks: &'a mut [Block],
    chunk_x: i32,
    chunk_z: i32,
}

impl Carve<'_> {
    fn get(&self, x: i32, y: i32, z: i32) -> u16 {
        if !(0..16).contains(&x) || !(0..16).contains(&z) || !(0..256).contains(&y) {
            return 0;
        }
        self.blocks[index(x, y, z)].id()
    }

    fn set(&mut self, x: i32, y: i32, z: i32, id: u16) {
        if (0..16).contains(&x) && (0..16).contains(&z) && (0..256).contains(&y) {
            self.blocks[index(x, y, z)] = Block::new(id, 0);
        }
    }

    /// `func_180707_a`, the ravine walk.
    #[allow(clippy::too_many_arguments)]
    fn walk(
        &mut self,
        seed: i64,
        start_x: f64,
        start_y: f64,
        start_z: f64,
        thickness: f32,
        mut yaw: f32,
        mut pitch: f32,
        mut step: i32,
        mut steps: i32,
        height_modifier: f64,
    ) {
        let mut random = JavaRandom::new(seed);
        let target_x = f64::from(self.chunk_x * 16 + 8);
        let target_z = f64::from(self.chunk_z * 16 + 8);
        let mut yaw_delta = 0.0f32;
        let mut pitch_delta = 0.0f32;

        if steps <= 0 {
            let limit = crate::caves_gen::RANGE * 16 - 16;
            steps = limit - random.next_int_bound(limit / 4);
        }
        if step == -1 {
            step = steps / 2;
        }

        // The vertical profile, drawn before the walk: one entry per y, redrawn when
        // `nextInt(3) == 0`, and squared.
        let mut profile = [0.0f32; 256];
        let mut scale = 1.0f32;
        for (index, entry) in profile.iter_mut().enumerate() {
            if index == 0 || random.next_int_bound(3) == 0 {
                scale = 1.0 + random.next_float() * random.next_float() * 1.0;
            }
            *entry = scale * scale;
        }

        if std::env::var_os("CAVE_DEBUG").is_some() {
            eprintln!("RAVINEWALK seed {seed} step {step} steps {steps}");
        }
        let mut x = start_x;
        let mut y = start_y;
        let mut z = start_z;

        while step < steps {
            let radius = 1.5 + f64::from(
                sin_f(step as f32 * std::f32::consts::PI / steps as f32) * thickness * 1.0f32,
            );
            let mut vertical = radius * height_modifier;
            let mut radius = radius;
            radius *= f64::from(random.next_float() * 0.25 + 0.75);
            vertical *= f64::from(random.next_float() * 0.25 + 0.75);

            let f2 = cos_f(pitch);
            let f3 = sin_f(pitch);
            x += f64::from(cos_f(yaw) * f2);
            y += f64::from(f3);
            z += f64::from(sin_f(yaw) * f2);

            pitch *= 0.7f32;
            pitch += pitch_delta * 0.05f32;
            yaw += yaw_delta * 0.05f32;
            pitch_delta *= 0.8f32;
            yaw_delta *= 0.5f32;
            pitch_delta += (random.next_float() - random.next_float()) * random.next_float() * 2.0f32;
            yaw_delta += (random.next_float() - random.next_float()) * random.next_float() * 4.0f32;

            if std::env::var_os("CAVE_DEBUG").is_some() && step < 3 {
                eprintln!("RAVINESTEP {step} {x:.6} {y:.6} {z:.6} r {radius:.6} v {vertical:.6} yaw {yaw:.6} pitch {pitch:.6}");
            }
            if random.next_int_bound(4) != 0 {
                let dx = x - target_x;
                let dz = z - target_z;
                let remaining = f64::from(steps - step);
                let reach = f64::from(thickness + 2.0f32 + 16.0f32);
                if dx * dx + dz * dz - remaining * remaining > reach * reach {
                    return;
                }
                if x >= target_x - 16.0 - radius * 2.0
                    && z >= target_z - 16.0 - radius * 2.0
                    && x <= target_x + 16.0 + radius * 2.0
                    && z <= target_z + 16.0 + radius * 2.0
                {
                    let low_x = (floor(x - radius) - self.chunk_x * 16 - 1).max(0);
                    let high_x = (floor(x + radius) - self.chunk_x * 16 + 1).min(16);
                    let low_y = (floor(y - vertical) - 1).max(1);
                    let high_y = (floor(y + vertical) + 1).min(248);
                    let low_z = (floor(z - radius) - self.chunk_z * 16 - 1).max(0);
                    let high_z = (floor(z + radius) - self.chunk_z * 16 + 1).min(16);

                    if std::env::var_os("CAVE_DEBUG").is_some() {
                        eprintln!(
                            "RAVINEROOM step {step} centre {x:.6} {y:.6} {z:.6} radius {radius:.6} vertical {vertical:.6} x {low_x}..{high_x} y {low_y}..{high_y} z {low_z}..{high_z}"
                        );
                    }
                    let mut wet = false;
                    for yy in low_x..high_x {
                        for zz in low_z..high_z {
                            for gy in (low_y - 1..=high_y).rev() {
                                let id = self.get(yy, gy, zz);
                                if id == ID_WATER || id == ID_FLOWING_WATER {
                                    wet = true;
                                }
                                if id == ID_LAVA && gy != low_y - 1 && gy != high_y - 1 {
                                    wet = true;
                                }
                            }
                        }
                    }

                    if !wet {
                        for cx in low_x..high_x {
                            let nx = (f64::from(cx + self.chunk_x * 16) + 0.5 - x) / radius;
                            for cz in low_z..high_z {
                                let nz = (f64::from(cz + self.chunk_z * 16) + 0.5 - z) / radius;
                                if nx * nx + nz * nz < 1.0 {
                                    let mut gy = high_y;
                                    while gy > low_y {
                                        let ny = (f64::from(gy - 1) + 0.5 - y) / vertical;
                                        let profile_scale = profile[gy as usize];
                                        if (nx * nx + nz * nz) * f64::from(profile_scale)
                                            + ny * ny / 6.0
                                            < 1.0
                                        {
                                            let here = self.get(cx, gy - 1, cz);
                                            if replaceable(here) {
                                                if gy - 1 < 10 {
                                                    self.set(cx, gy - 1, cz, ID_LAVA);
                                                } else {
                                                    self.set(cx, gy - 1, cz, 0);
                                                }
                                            }
                                        }
                                        gy -= 1;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            step += 1;
        }
    }
}

/// One neighbourhood cell's ravines.
fn carve_cell(random: &mut JavaRandom, chunk_x: i32, chunk_z: i32, carve_x: i32, carve_z: i32, carve: &mut Carve) {
    if random.next_int_bound(50) != 0 {
        return;
    }
    let start_x = carve_x * 16 + random.next_int_bound(16);
    let height_root = random.next_int_bound(40) + 8;
    let start_y = random.next_int_bound(height_root) + 20;
    let start_z = carve_z * 16 + random.next_int_bound(16);
    let x = f64::from(start_x);
    let y = f64::from(start_y);
    let z = f64::from(start_z);

    let yaw = random.next_float() * std::f32::consts::PI * 2.0;
    let pitch = (random.next_float() - 0.5) * 2.0 / 8.0;
    let thickness = (random.next_float() * 2.0 + random.next_float()) * 2.0;
    let seed = random.next_long();
    if std::env::var_os("CAVE_DEBUG").is_some() {
        eprintln!(
            "RAVINEARGS {carve_x},{carve_z},{sx},{sy},{sz},{thickness:.6},{yaw:.6},{pitch:.6},{seed}",
            sx = x as i32,
            sy = y as i32,
            sz = z as i32
        );
    }
    carve.walk(seed, x, y, z, thickness, yaw, pitch, 0, 0, 3.0);
}

/// The seed `func_73153_a` uses for a chunk's decoration.
///
/// Two `nextLong` draws off a random seeded with the world seed, each forced odd with
/// `/ 2 * 2 + 1`, then combined with the chunk coordinates. The oddness matters: it
/// makes the multiplier invertible so neighbouring chunks decorrelate.
pub fn populate_seed(world_seed: i64, chunk_x: i32, chunk_z: i32) -> i64 {
    let mut random = JavaRandom::new(world_seed);
    let a = random.next_long() / 2 * 2 + 1;
    let b = random.next_long() / 2 * 2 + 1;
    i64::from(chunk_x)
        .wrapping_mul(a)
        .wrapping_add(i64::from(chunk_z).wrapping_mul(b))
        ^ world_seed
}

/// Carves ravines into `chunk_x, chunk_z`, after the caves as the provider does.
pub fn carve(world_seed: i64, chunk_x: i32, chunk_z: i32, blocks: &mut [Block]) {
    let mut seed_random = JavaRandom::new(world_seed);
    let long_a = seed_random.next_long();
    let long_b = seed_random.next_long();

    let mut carve = Carve {
        blocks,
        chunk_x,
        chunk_z,
    };
    for i in chunk_x - crate::caves_gen::RANGE..=chunk_x + crate::caves_gen::RANGE {
        for j in chunk_z - crate::caves_gen::RANGE..=chunk_z + crate::caves_gen::RANGE {
            let mut random = JavaRandom::new(world_seed);
            random.set_seed(
                i64::from(i).wrapping_mul(long_a) ^ i64::from(j).wrapping_mul(long_b) ^ world_seed,
            );
            carve_cell(&mut random, chunk_x, chunk_z, i, j, &mut carve);
        }
    }
}
