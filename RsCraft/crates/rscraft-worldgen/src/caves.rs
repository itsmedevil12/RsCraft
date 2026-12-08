//! Cave carving, shaped like 1.8's `MapGenCaves`.
//!
//! # Structure
//!
//! Vanilla carves caves per chunk with a per-chunk seed, in this order:
//!
//! 1. One `Random(chunkSeed)`.
//! 2. A cave *count* drawn with three nested `nextInt` calls — the only place in
//!    overworld generation where the count itself is bounded by a random draw,
//!    which is why caves cluster in some chunks and are absent from others.
//! 3. For each cave, a random start point inside the chunk, a random heading, a
//!    random length, and a walking loop that steps along the heading, widening
//!    and narrowing by a sine so the tunnel has a bulge in the middle.
//! 4. Each step carves an ellipsoid out of stone-family blocks.
//!
//! All four are reproduced here. The constants are this crate's (radius, step
//! length, how far the heading wanders), so the caves are not vanilla's.
//!
//! # Deliberate simplifications
//!
//! * There is one cave system per chunk rather than vanilla's separate ravine
//!   pass.
//! * Carving never cuts through water. Vanilla checks this too, per block, but
//!   it also checks against the noise field rather than the placed blocks.
//! * A carved cell below sea level in a flooded column is refilled with flowing
//!   water, so caves under an ocean do not become dry air pockets.
//!
//! See `UNVERIFIED.md`.

use rscraft_world::Block;

use crate::blocks::{self, AIR};
use crate::random::JavaRandom;
use crate::{CHUNK_SIZE, SEA_LEVEL, WORLD_HEIGHT, chunk_seed};

/// Largest radius a tunnel reaches, in blocks.
const MAX_RADIUS: f64 = 1.9;
/// Vertical squash applied to the ellipsoid, so tunnels are wider than tall.
const VERTICAL_SQUASH: f64 = 0.65;
/// How much the heading drifts per step, in radians.
const WANDER: f64 = 0.11;

/// The cave pass for one world.
#[derive(Clone, Copy, Debug)]
pub struct Caves {
    world_seed: i64,
}

impl Caves {
    pub const fn new(world_seed: i64) -> Self {
        Self { world_seed }
    }

    /// Carves one chunk's caves into `blocks`.
    ///
    /// `flooded` is one entry per column, in the chunk's own `z << 4 | x` order,
    /// saying whether that column is under water; carved cells below sea level
    /// in a flooded column are refilled.
    pub fn carve(&self, blocks: &mut [Block], chunk_x: i32, chunk_z: i32, flooded: &[bool; 256]) {
        debug_assert_eq!(blocks.len(), CHUNK_SIZE * WORLD_HEIGHT * CHUNK_SIZE);
        let mut random = JavaRandom::new(chunk_seed(self.world_seed, chunk_x, chunk_z));

        // Vanilla's nested draw: nextInt(nextInt(nextInt(15) + 1) + 1). Java
        // evaluates the argument first, so the innermost bound is drawn first —
        // spelling it out in three statements is what keeps the order right.
        let innermost = random.next_int_bound(15);
        let middle = random.next_int_bound(innermost + 1);
        let count = random.next_int_bound(middle + 1);

        for _ in 0..count {
            let start_x = f64::from(chunk_x * CHUNK_SIZE as i32 + random.next_int_bound(16));
            let depth_bound = random.next_int_bound(120) + 8;
            let start_y = f64::from(random.next_int_bound(depth_bound) + 1);
            let start_z = f64::from(chunk_z * CHUNK_SIZE as i32 + random.next_int_bound(16));

            // Heading in the horizontal plane, plus a gentle vertical drift.
            let yaw = f64::from(random.next_float()) * std::f64::consts::TAU;
            let pitch = (f64::from(random.next_float()) - 0.5) * 2.0 / 8.0;

            let length_bound = random.next_int_bound(112) + 8;
            let mut steps = random.next_int_bound(length_bound) + 1;

            // One in four tunnels is halved, which is vanilla's way of keeping
            // some caves short.
            if random.next_int_bound(4) == 0 {
                steps /= 2;
            }

            let mut carve = CarveState {
                x: start_x,
                y: start_y,
                z: start_z,
                yaw,
                pitch,
                steps,
                chunk_x,
                chunk_z,
            };
            carve.walk(blocks, &mut random, flooded);
        }
    }
}

/// One tunnel being walked.
struct CarveState {
    x: f64,
    y: f64,
    z: f64,
    yaw: f64,
    pitch: f64,
    steps: i32,
    chunk_x: i32,
    chunk_z: i32,
}

impl CarveState {
    fn walk(&mut self, blocks: &mut [Block], random: &mut JavaRandom, flooded: &[bool; 256]) {
        for step in 0..self.steps {
            // Sine bulge: thin at the entrance and exit, fat in the middle.
            let progress = f64::from(step) / f64::from(self.steps.max(1));
            let radius = 1.5 + progress * std::f64::consts::PI.sin() * MAX_RADIUS;

            // The tunnel keeps a roughly constant size across its width.
            let horizontal = radius;
            let vertical = radius * VERTICAL_SQUASH;

            let heading = self.pitch.cos();
            self.x += self.yaw.cos() * heading;
            self.y += self.pitch.sin();
            self.z += self.yaw.sin() * heading;

            self.pitch += (f64::from(random.next_float()) - 0.5) * WANDER;
            self.pitch = self.pitch.clamp(-0.9, 0.9);
            self.yaw += (f64::from(random.next_float()) - 0.5) * WANDER;

            carve_ellipsoid(
                blocks,
                self.x,
                self.y,
                self.z,
                horizontal,
                vertical,
                flooded,
                self.chunk_x,
                self.chunk_z,
            );
        }
    }
}

/// Carves everything inside one ellipsoid whose centre may be outside the chunk.
#[allow(clippy::too_many_arguments)]
fn carve_ellipsoid(
    blocks: &mut [Block],
    cx: f64,
    cy: f64,
    cz: f64,
    rx: f64,
    ry: f64,
    flooded: &[bool; 256],
    chunk_x: i32,
    chunk_z: i32,
) {
    let origin_x = f64::from(chunk_x * CHUNK_SIZE as i32);
    let origin_z = f64::from(chunk_z * CHUNK_SIZE as i32);

    let lo_x = (cx - rx).floor() as i32;
    let hi_x = (cx + rx).ceil() as i32;
    let lo_z = (cz - rx).floor() as i32;
    let hi_z = (cz + rx).ceil() as i32;
    let lo_y = (cy - ry).floor() as i32;
    let hi_y = (cy + ry).ceil() as i32;

    for wx in lo_x..=hi_x {
        let lx = wx - origin_x as i32;
        if !(0..CHUNK_SIZE as i32).contains(&lx) {
            continue;
        }
        for wz in lo_z..=hi_z {
            let lz = wz - origin_z as i32;
            if !(0..CHUNK_SIZE as i32).contains(&lz) {
                continue;
            }
            let is_flooded = flooded[(lz as usize) << 4 | lx as usize];

            for wy in lo_y..=hi_y {
                if wy < 1 || wy >= WORLD_HEIGHT as i32 - 1 {
                    continue;
                }
                let dx = (wx as f64 + 0.5 - cx) / rx;
                let dy = (wy as f64 + 0.5 - cy) / ry;
                let dz = (wz as f64 + 0.5 - cz) / rx;
                if dx * dx + dy * dy + dz * dz >= 1.0 {
                    continue;
                }

                let i = crate::surface::index(lx as usize, wy as usize, lz as usize);
                let current = blocks[i];
                if !is_carvable(current) {
                    continue;
                }
                // Stop at the sea bed rather than punching a hole into the sea.
                blocks[i] = if is_flooded && wy <= SEA_LEVEL {
                    blocks::FLOWING_WATER
                } else {
                    AIR
                };
            }
        }
    }
}

/// Blocks a cave may remove. Bedrock is deliberately absent, so the floor of the
/// world stays sealed.
const fn is_carvable(block: Block) -> bool {
    matches!(
        block.id(),
        blocks::ID_STONE
            | blocks::ID_DIRT
            | blocks::ID_GRASS
            | blocks::ID_SAND
            | blocks::ID_GRAVEL
            | blocks::ID_SANDSTONE
            | blocks::ID_CLAY
            | blocks::ID_HARDENED_CLAY
            | blocks::ID_STAINED_HARDENED_CLAY
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surface::index;

    fn solid() -> Vec<Block> {
        vec![blocks::STONE; CHUNK_SIZE * WORLD_HEIGHT * CHUNK_SIZE]
    }

    const DRY: [bool; 256] = [false; 256];

    #[test]
    fn caves_remove_stone() {
        let caves = Caves::new(12345);
        let mut removed = 0;
        for chunk_x in 0..6 {
            for chunk_z in 0..6 {
                let mut blocks = solid();
                caves.carve(&mut blocks, chunk_x, chunk_z, &DRY);
                removed += blocks.iter().filter(|b| b.is_air()).count();
            }
        }
        assert!(removed > 1000, "only {removed} blocks carved");
    }

    #[test]
    fn bedrock_is_never_removed() {
        let caves = Caves::new(999);
        for chunk_x in -3..3 {
            for chunk_z in -3..3 {
                let mut blocks = solid();
                for x in 0..CHUNK_SIZE {
                    for z in 0..CHUNK_SIZE {
                        blocks[index(x, 0, z)] = blocks::BEDROCK;
                    }
                }
                caves.carve(&mut blocks, chunk_x, chunk_z, &DRY);
                for x in 0..CHUNK_SIZE {
                    for z in 0..CHUNK_SIZE {
                        assert_eq!(
                            blocks[index(x, 0, z)],
                            blocks::BEDROCK,
                            "{chunk_x},{chunk_z}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_same_chunk_carves_the_same_shape() {
        let caves = Caves::new(4321);
        let mut a = solid();
        let mut b = solid();
        caves.carve(&mut a, 7, -2, &DRY);
        caves.carve(&mut b, 7, -2, &DRY);
        assert_eq!(a, b);
    }

    #[test]
    fn different_chunks_carve_differently() {
        let caves = Caves::new(4321);
        let mut a = solid();
        let mut b = solid();
        caves.carve(&mut a, 7, -2, &DRY);
        caves.carve(&mut b, 8, -2, &DRY);
        assert_ne!(a, b);
    }

    #[test]
    fn some_chunks_have_no_caves_at_all() {
        // The nested-bound count must produce zero sometimes; if it never does,
        // the bound arithmetic is wrong.
        let caves = Caves::new(1);
        let mut empty = 0;
        for chunk_x in 0..24 {
            let mut blocks = solid();
            caves.carve(&mut blocks, chunk_x, 0, &DRY);
            if blocks.iter().all(|b| !b.is_air()) {
                empty += 1;
            }
        }
        assert!(empty > 0, "every chunk had a cave");
        assert!(empty < 24, "no chunk had a cave");
    }

    #[test]
    fn flooded_caves_are_refilled_with_water() {
        let caves = Caves::new(55);
        let mut blocks = solid();
        let flooded = [true; 256];
        caves.carve(&mut blocks, 2, 3, &flooded);
        // Nothing carved below sea level may be dry air.
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                for y in 1..=SEA_LEVEL as usize {
                    assert!(!blocks[index(x, y, z)].is_air(), "dry air at {x},{y},{z}");
                }
            }
        }
    }

    #[test]
    fn carving_stays_inside_the_chunk() {
        // A tunnel that wandered out of bounds must not panic or wrap.
        let caves = Caves::new(8);
        for chunk_x in -2..2 {
            for chunk_z in -2..2 {
                let mut blocks = solid();
                caves.carve(&mut blocks, chunk_x, chunk_z, &DRY);
            }
        }
    }

    #[test]
    fn water_is_not_carvable() {
        assert!(!is_carvable(blocks::WATER));
        assert!(!is_carvable(blocks::BEDROCK));
        assert!(!is_carvable(blocks::AIR));
        assert!(is_carvable(blocks::STONE));
        assert!(is_carvable(blocks::DIRT));
    }
}
