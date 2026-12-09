//! `MapGenCaves`: the cave carver.
//!
//! Structure, from `MapGenBase.func_175792_a` and `MapGenCaves.func_180701_a`:
//! every chunk is carved by the `range` (8) neighborhood around it, because a cavern
//! started in one chunk may reach into its neighbours. The random is reseeded per
//! neighbour with `i * long1 ^ j * long2 ^ worldSeed`, where the two longs are drawn
//! once from a random seeded with the world seed. Only the target chunk's blocks are
//! written, and the write bounds are offset by the target chunk, which is why the
//! same neighbour carve gives different results in different chunks.
//!
//! Floats are kept as `f32` wherever the original uses `float`, because the carve is
//! a chain of `MathHelper.func_76126_a/cos` calls whose rounding decides whether a
//! block is inside the tunnel.

use crate::random::JavaRandom;
use rscraft_world::block::Block;

const ID_STONE: u16 = 1;
const ID_GRASS: u16 = 2;
const ID_DIRT: u16 = 3;
const ID_LAVA: u16 = 10;
const ID_SAND: u16 = 12;
const ID_GRAVEL: u16 = 13;
const ID_SANDSTONE: u16 = 24;
const ID_WATER: u16 = 9;
const ID_MYCELIUM: u16 = 110;
const ID_HARDENED_CLAY: u16 = 159;
const ID_RED_SANDSTONE: u16 = 179;
const ID_STAINED_CLAY: u16 = 172;
const ID_SNOW_LAYER: u16 = 78;
const ID_FLOWING_WATER: u16 = 8;

/// Carve counters, for the diagnostic.
pub mod log {
    use std::sync::atomic::{AtomicU64, Ordering};
    pub static ROOMS: AtomicU64 = AtomicU64::new(0);
    pub static CARVED: AtomicU64 = AtomicU64::new(0);
    pub static WET: AtomicU64 = AtomicU64::new(0);
    pub fn snapshot() -> (u64, u64, u64) {
        (ROOMS.load(Ordering::Relaxed), CARVED.load(Ordering::Relaxed), WET.load(Ordering::Relaxed))
    }
}

/// `MapGenBase.field_75040_a`, the carve range in chunks.
pub const RANGE: i32 = 8;

#[inline]
fn floor(value: f64) -> i32 {
    value.floor() as i32
}

/// `MathHelper.func_76126_a`: `(float)Math.sin` of a float.
#[inline]
fn sin_f(value: f32) -> f32 {
    f64::from(value).sin() as f32
}

/// `MathHelper.func_76134_b`: `(float)Math.cos` of a float.
#[inline]
fn cos_f(value: f32) -> f32 {
    f64::from(value).cos() as f32
}

#[inline]
fn index(x: i32, y: i32, z: i32) -> usize {
    ((y as usize) << 8) | ((z as usize) << 4) | (x as usize)
}

/// `func_175793_a`: whether the carver may replace this block.
///
/// The decompiled listing names eleven fields and mangles the sand/gravel clause. The
/// ids are from `probe/CaveBlocks.java`: stone 1, grass 2, dirt 3, sand 12, gravel 13,
/// sandstone 24, snow layer 78, mycelium 110, hardened clay 159, stained clay 172,
/// red sandstone 179. Sand and gravel are unconditional; the material test in the
/// original is on the block itself, which is never water.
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

/// The state of one `func_175792_a` call: the target chunk plus its biome tops.
struct Carve<'a> {
    blocks: &'a mut [Block],
    biomes: &'a [i32; 256],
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

    /// `MapGenBase.func_175792_a` for one neighbourhood cell.
    #[allow(clippy::too_many_arguments)]
    fn room(
        &mut self,
        seed: i64,
        chunk_x: i32,
        chunk_z: i32,
        start_x: f64,
        start_y: f64,
        start_z: f64,
        thickness: f32,
        mut yaw: f32,
        mut pitch: f32,
        step: i32,
        steps: i32,
        height_modifier: f64,
    ) {
        let mut random = JavaRandom::new(seed);
        let debug = std::env::var_os("CAVE_DEBUG").is_some();
        if debug {
            eprintln!(
                "ROOMARGS seed {seed} chunk {chunk_x} {chunk_z} start {start_x} {start_y} {start_z} \
                 thickness {thickness} yaw {yaw} pitch {pitch} step {step} steps {steps} hm {height_modifier}"
            );
        }
        let mut x = start_x;
        let mut y = start_y;
        let mut z = start_z;
        let target_x = f64::from(self.chunk_x * 16 + 8);
        let target_z = f64::from(self.chunk_z * 16 + 8);
        let mut yaw_delta = 0.0f32;
        let mut pitch_delta = 0.0f32;

        let mut step = step;
        let mut steps = steps;
        if steps <= 0 {
            let limit = RANGE * 16 - 16;
            steps = limit - random.next_int_bound(limit / 4);
        }
        let mut carved_through_middle = false;
        if step == -1 {
            step = steps / 2;
            carved_through_middle = true;
        }
        let split_at = random.next_int_bound(steps / 2) + steps / 4;

        let wide = random.next_int_bound(6) == 0;
        while step < steps {
            let radius = 1.5 + f64::from(
                sin_f(step as f32 * std::f32::consts::PI / steps as f32) * thickness * 1.0f32,
            );
            let vertical = radius * height_modifier;
            let f2 = cos_f(pitch);
            let f3 = sin_f(pitch);
            x += f64::from(cos_f(yaw) * f2);
            y += f64::from(f3);
            z += f64::from(sin_f(yaw) * f2);

            if wide {
                pitch *= 0.92f32;
            } else {
                pitch *= 0.7f32;
            }
            pitch += pitch_delta * 0.1f32;
            yaw += yaw_delta * 0.1f32;
            pitch_delta *= 0.9f32;
            yaw_delta *= 0.75f32;
            pitch_delta += (random.next_float() - random.next_float()) * random.next_float() * 2.0f32;
            yaw_delta += (random.next_float() - random.next_float()) * random.next_float() * 4.0f32;

            log::ROOMS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if !carved_through_middle && step == split_at && thickness > 1.0f32 && steps > 0 {
                let left_seed = random.next_long();
                let left_thickness = random.next_float() * 0.5 + 0.5;
                self.room(
                    left_seed,
                    chunk_x,
                    chunk_z,
                    x,
                    y,
                    z,
                    left_thickness,
                    yaw - (std::f32::consts::PI / 2.0),
                    pitch / 3.0,
                    step,
                    steps,
                    1.0,
                );
                let right_seed = random.next_long();
                let right_thickness = random.next_float() * 0.5 + 0.5;
                self.room(
                    right_seed,
                    chunk_x,
                    chunk_z,
                    x,
                    y,
                    z,
                    right_thickness,
                    yaw + (std::f32::consts::PI / 2.0),
                    pitch / 3.0,
                    step,
                    steps,
                    1.0,
                );
                return;
            }

            if carved_through_middle || random.next_int_bound(4) != 0 {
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

                    if debug {
                        eprintln!(
                            "ROOM step {step} centre {x:.6} {y:.6} {z:.6} radius {radius:.6} \
                             vertical {vertical:.6} x {low_x}..{high_x} y {low_y}..{high_y} z {low_z}..{high_z}"
                        );
                    }
                    let detail = std::env::var_os("CAVE_ROOM_DETAIL").is_some();
                    let mut sphere_hits = 0u64;
                    let mut inner_hits = 0u64;
                    let mut refused = 0u64;
                    let mut placed = 0u64;
                    // Refuse to carve if the tunnel would break into water or lava.
                    let mut wet = false;
                    for yy in low_x..high_x {
                        for zz in low_z..high_z {
                            for gy in (low_y - 1..=high_y).rev() {
                                let block = self.get(yy, gy, zz);
                                if block == ID_WATER || block == ID_FLOWING_WATER {
                                    wet = true;
                                }
                                if block == ID_LAVA && gy != low_y - 1 && gy != high_y - 1 {
                                    wet = true;
                                }
                            }
                        }
                    }

                    if wet {
                        log::WET.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    }
                    if !wet {
                        for cx in low_x..high_x {
                            let nx = (f64::from(cx + self.chunk_x * 16) + 0.5 - x) / radius;
                            for cz in low_z..high_z {
                                let nz = (f64::from(cz + self.chunk_z * 16) + 0.5 - z) / radius;
                                let mut broke_surface = false;
                                if nx * nx + nz * nz < 1.0 {
                                    sphere_hits += 1;
                                    let mut gy = high_y;
                                    while gy > low_y {
                                        let ny = (f64::from(gy - 1) + 0.5 - y) / vertical;
                                        if ny > -0.7 && nx * nx + ny * ny + nz * nz < 1.0 {
                                            inner_hits += 1;
                                            let above = self.get(cx, gy - 1, cz);
                                            if above == ID_GRASS || above == ID_MYCELIUM {
                                                broke_surface = true;
                                            }
                                            if !replaceable(above) {
                                                refused += 1;
                                            }
                                            if replaceable(above) {
                                                placed += 1;
                                                log::CARVED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                                                if gy - 1 < 10 {
                                                    self.set(cx, gy - 1, cz, ID_LAVA);
                                                } else {
                                                    self.set(cx, gy - 1, cz, 0);
                                                }
                                                if broke_surface && self.get(cx, gy - 2, cz) == ID_DIRT
                                                {
                                                    let biome = self.biomes[cx as usize + cz as usize * 16];
                                                    let top = crate::surface_layers::top_block(biome);
                                                    self.set(cx, gy - 2, cz, top);
                                                }
                                            }
                                        }
                                        gy -= 1;
                                    }
                                }
                            }
                        }
                    }
                    if detail {
                        eprintln!(
                            "ROOMDETAIL step {step} window x {low_x}..{high_x} y {low_y}..{high_y} z {low_z}..{high_z} sphere {sphere_hits} inner {inner_hits} refused {refused} placed {placed} wet {wet}"
                        );
                    }
                }
            }
            step += 1;
        }
    }
}

/// `MapGenCaves.func_180701_a` for one neighbourhood chunk.
fn carve_cell(
    random: &mut JavaRandom,
    chunk_x: i32,
    chunk_z: i32,
    carve_x: i32,
    carve_z: i32,
    carve: &mut Carve,
) {
    let inner = random.next_int_bound(15) + 1;
    let outer = random.next_int_bound(inner) + 1;
    let mut count = random.next_int_bound(outer);
    if random.next_int_bound(7) != 0 {
        count = 0;
    }
    for _ in 0..count {
        let x = f64::from(carve_x * 16 + random.next_int_bound(16));
        let height_bound = random.next_int_bound(120) + 8;
        let y = f64::from(random.next_int_bound(height_bound));
        let z = f64::from(carve_z * 16 + random.next_int_bound(16));
        let mut branches = 1;
        if random.next_int_bound(4) == 0 {
            // `func_180703_a(this.rand.nextLong(), ...)` evaluates the seed first, then
            // the body draws `1.0F + this.field_75038_b.nextFloat() * 6.0F` from the
            // same cell random, so the order is nextLong then nextFloat.
            let room_seed = random.next_long();
            let thickness = 1.0 + random.next_float() * 6.0;
            carve.room(room_seed, chunk_x, chunk_z, x, y, z, thickness, 0.0, 0.0, -1, -1, 0.5);
            branches += random.next_int_bound(4);
        }
        for _ in 0..branches {
            let yaw = random.next_float() * std::f32::consts::PI * 2.0;
            let pitch = (random.next_float() - 0.5) * 2.0 / 8.0;
            let mut thickness = random.next_float() * 2.0 + random.next_float();
            if random.next_int_bound(10) == 0 {
                thickness *= random.next_float() * random.next_float() * 3.0 + 1.0;
            }
            let room_seed = random.next_long();
            carve.room(room_seed, chunk_x, chunk_z, x, y, z, thickness, yaw, pitch, 0, 0, 1.0);
        }
    }
}

/// Carves `chunk_x, chunk_z` in place, exactly as the provider does after the surface.
pub fn carve(world_seed: i64, chunk_x: i32, chunk_z: i32, blocks: &mut [Block], biomes: &[i32; 256]) {
    let mut seed_random = JavaRandom::new(world_seed);
    let long_a = seed_random.next_long();
    let long_b = seed_random.next_long();

    let mut carve = Carve {
        blocks,
        biomes,
        chunk_x,
        chunk_z,
    };

    for i in chunk_x - RANGE..=chunk_x + RANGE {
        for j in chunk_z - RANGE..=chunk_z + RANGE {
            let mut random = JavaRandom::new(world_seed);
            random.set_seed(
                i64::from(i).wrapping_mul(long_a) ^ i64::from(j).wrapping_mul(long_b) ^ world_seed,
            );
            carve_cell(&mut random, chunk_x, chunk_z, i, j, &mut carve);
        }
    }
}
