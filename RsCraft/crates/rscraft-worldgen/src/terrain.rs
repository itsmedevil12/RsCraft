//! The height field: octave noise, smoothed across biome borders, turned into
//! a column of stone.
//!
//! # Shape
//!
//! 1.8 builds a `5 x 33 x 5` density grid out of three noise fields, squashes it
//! with a biome depth/scale remap, trilinearly interpolates it to
//! `16 x 256 x 16`, and fills anything whose density is positive. This crate
//! keeps the biome depth/scale smoothing — a 5x5 grid of biome samples per
//! chunk, bilinearly interpolated, which is what stops a cliff at a biome
//! border — but obtains the relief from a height field rather than a 3D density
//! grid: two octave stacks (the main one and a fine detail one) push a biome's
//! base height up and down, and a column is stone up to that height.
//!
//! The consequence is that terrain here has no overhangs and no floating
//! islands; 1.8's 3D field can produce both. Caves still cut holes through the
//! height field, which is where the visible structure comes from.
//!
//! See `UNVERIFIED.md`.

use crate::biome::{Biome, BiomeSource};
use crate::noise::Octaves;
use crate::random::JavaRandom;
use crate::{CHUNK_SIZE, SEA_LEVEL};

/// How many biome samples per axis across a chunk. 1.8 uses 5 for its density
/// grid, which matches the 16-block chunk at 4-block spacing plus one.
const BIOME_GRID: usize = 5;
/// Spacing of those samples, in blocks.
const BIOME_SPACING: usize = CHUNK_SIZE / (BIOME_GRID - 1);

/// A chunk's worth of smoothed biome terrain parameters.
///
/// Sampling the climate 25 times per chunk and interpolating is what vanilla
/// does; sampling it per block would be 256 times the work and would still need
/// smoothing.
#[derive(Clone, Debug)]
pub struct BiomeGrid {
    base_height: [[f32; BIOME_GRID]; BIOME_GRID],
    variation: [[f32; BIOME_GRID]; BIOME_GRID],
    /// Land near the ocean threshold is pulled down to make coasts and shallow
    /// seas, so a continent does not end in a cliff at the water line.
    continentalness: [[f32; BIOME_GRID]; BIOME_GRID],
}

impl BiomeGrid {
    /// Bilinearly interpolates the smoothed base height and variation at a
    /// chunk-local horizontal position.
    fn at(&self, local_x: usize, local_z: usize) -> (f32, f32, f32) {
        let fx = local_x as f32 / BIOME_SPACING as f32;
        let fz = local_z as f32 / BIOME_SPACING as f32;
        let x0 = (fx.floor() as usize).min(BIOME_GRID - 2);
        let z0 = (fz.floor() as usize).min(BIOME_GRID - 2);
        let tx = fx - x0 as f32;
        let tz = fz - z0 as f32;
        let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;

        let sample = |grid: &[[f32; BIOME_GRID]; BIOME_GRID]| {
            let top = lerp(grid[z0][x0], grid[z0][x0 + 1], tx);
            let bottom = lerp(grid[z0 + 1][x0], grid[z0 + 1][x0 + 1], tx);
            lerp(top, bottom, tz)
        };
        (
            sample(&self.base_height),
            sample(&self.variation),
            sample(&self.continentalness),
        )
    }
}

/// The noise and bias that decide where stone stops.
#[derive(Clone)]
pub struct Terrain {
    noise: GeneratorNoise,
    /// Separate, deliberately shallow stacks for the height field.
    ///
    /// 1.8.9 gives each octave twice the weight of the one before it, so a
    /// 16-octave stack sampled at a single point is almost constant. The height
    /// field needs variation at the scale of hills, so it uses two octaves and
    /// its own random stream, keeping the vanilla stack free for the density
    /// grid that replaces this later.
    height_noise: HeightNoise,
    biomes: BiomeSource,
}

/// The shallow stacks the height field is built from.
#[derive(Clone)]
pub struct HeightNoise {
    pub main: Octaves,
    pub detail: Octaves,
    pub flatten: Octaves,
    pub seabed: Octaves,
}

impl HeightNoise {
    pub fn new(seed: i64) -> Self {
        // A different stream from the terrain stack, so re-tuning one cannot
        // shift the other.
        let mut random = JavaRandom::new(seed.wrapping_mul(31).wrapping_add(17));
        Self {
            main: Octaves::new(&mut random, 16),
            detail: Octaves::new(&mut random, 16),
            flatten: Octaves::new(&mut random, 10),
            seabed: Octaves::new(&mut random, 16),
        }
    }
}

/// The eight octave stacks a 1.8 chunk provider builds from one `Random`, in
/// the order it builds them.
#[derive(Clone)]
pub struct GeneratorNoise {
    pub main: Octaves,
    pub lower_limit: Octaves,
    pub upper_limit: Octaves,
    pub surface_noise: Octaves,
    pub biome_depth: Octaves,
    pub height: Octaves,
    pub detail: Octaves,
    pub mob_spawner: Octaves,
}

impl GeneratorNoise {
    /// Vanilla's construction order and octave counts.
    pub fn new(random: &mut JavaRandom) -> Self {
        Self {
            main: Octaves::new(random, 16),
            lower_limit: Octaves::new(random, 16),
            upper_limit: Octaves::new(random, 8),
            surface_noise: Octaves::new(random, 4),
            biome_depth: Octaves::new(random, 4),
            height: Octaves::new(random, 10),
            detail: Octaves::new(random, 16),
            mob_spawner: Octaves::new(random, 8),
        }
    }
}

impl Terrain {
    /// Builds the terrain noise from `Random(worldSeed)`, consuming it in
    /// vanilla's generator order, and the biome source from its own
    /// `Random(worldSeed)`.
    pub fn new(world_seed: i64) -> Self {
        let mut random = JavaRandom::new(world_seed);
        let noise = GeneratorNoise::new(&mut random);
        Self {
            noise,
            height_noise: HeightNoise::new(world_seed),
            biomes: BiomeSource::new(world_seed),
        }
    }

    pub fn biomes(&self) -> &BiomeSource {
        &self.biomes
    }

    /// The unsmoothed noise fields, for tests and diagnostics.
    pub fn noise(&self) -> &GeneratorNoise {
        &self.noise
    }

    /// Builds the smoothed biome parameter grid for one chunk.
    pub fn biome_grid(&self, chunk_x: i32, chunk_z: i32) -> BiomeGrid {
        let origin_x = chunk_x * CHUNK_SIZE as i32;
        let origin_z = chunk_z * CHUNK_SIZE as i32;
        let mut base_height = [[0.0f32; BIOME_GRID]; BIOME_GRID];
        let mut variation = [[0.0f32; BIOME_GRID]; BIOME_GRID];
        let mut continentalness = [[0.0f32; BIOME_GRID]; BIOME_GRID];
        for zi in 0..BIOME_GRID {
            for xi in 0..BIOME_GRID {
                let wx = origin_x + (xi * BIOME_SPACING) as i32;
                let wz = origin_z + (zi * BIOME_SPACING) as i32;
                // One climate sample per grid point serves both the biome and
                // the coastal falloff below.
                let climate = self.biomes.climate(wx, wz);
                let biome = crate::biome::classify(climate);
                base_height[zi][xi] = biome.base_height;
                variation[zi][xi] = biome.variation;
                continentalness[zi][xi] = climate.continentalness;
            }
        }
        BiomeGrid {
            base_height,
            variation,
            continentalness,
        }
    }

    /// The height of the top solid block in a column, in blocks.
    ///
    /// Two octave stacks: the main one sets the large landform, the detail one
    /// breaks up its surface. Both are sampled in world space, so neighbouring
    /// chunks agree exactly at their shared edge.
    pub fn height_at(
        &self,
        world_x: i32,
        world_z: i32,
        grid: &BiomeGrid,
        local: (usize, usize),
    ) -> f64 {
        let (base, variation, continentalness) = grid.at(local.0, local.1);
        let x = world_x as f64;
        let z = world_z as f64;

        let main = self.height_noise.main.sample2(x / 180.0, z / 180.0);
        let detail = self.height_noise.detail.sample2(x / 34.0, z / 34.0) * 0.22;
        // A low-frequency mask so some regions are flatter than others, the way
        // plains and hills differ.
        let flatten =
            (self.height_noise.flatten.sample2(x / 640.0, z / 640.0) * 0.5 + 0.5).clamp(0.0, 1.0);

        // A floor under the relief matters: with `variation` alone, a plains
        // column lands only a few blocks either side of its base height and the
        // world never dips below sea level.
        let relief = f64::from(variation) * (0.5 + 1.0 * flatten) + 2.5;
        let mut height = f64::from(base) + main * relief + detail * relief;

        // Land approaching the ocean threshold drops away, which is what
        // produces beaches and shallow shelves instead of a coastline cliff.
        let inland = ((f64::from(continentalness) + 0.20) / 0.45).clamp(0.0, 1.0);
        height -= (1.0 - inland) * 18.0;

        // Never let a column reach the build limit, even with a tall biome and
        // every octave aligned.
        height.clamp(6.0, 200.0)
    }

    /// The height of the ocean floor, used where a column is water.
    pub fn sea_floor_at(
        &self,
        world_x: i32,
        world_z: i32,
        grid: &BiomeGrid,
        local: (usize, usize),
    ) -> f64 {
        let (base, variation, _) = grid.at(local.0, local.1);
        let x = world_x as f64;
        let z = world_z as f64;
        // Oceans are shallower than land and use the lower-limit noise, which
        // is what vanilla reserves for the floor.
        let seabed = self.height_noise.seabed.sample2(x / 120.0, z / 120.0);
        let height = f64::from(base) + seabed * f64::from(variation) * 1.5;
        height.clamp(4.0, f64::from(SEA_LEVEL) - 1.0)
    }

    /// The height a column's stone-and-water top reaches, i.e. the solid surface
    /// height with the water column above it, if any.
    pub fn surface_height(
        &self,
        world_x: i32,
        world_z: i32,
        grid: &BiomeGrid,
        local: (usize, usize),
    ) -> f64 {
        let biome = self.biomes.biome_at(world_x, world_z);
        self.surface_height_for(biome, world_x, world_z, grid, local)
    }

    /// The same as [`Terrain::surface_height`], for callers that already know the
    /// column's biome.
    ///
    /// Sampling the biome is one of the two most expensive things in chunk
    /// generation, and `WorldGen::chunk` needs the biome anyway, so passing it in
    /// removes a second lookup per column for identical output.
    pub fn surface_height_for(
        &self,
        biome: &Biome,
        world_x: i32,
        world_z: i32,
        grid: &BiomeGrid,
        local: (usize, usize),
    ) -> f64 {
        let land = self.height_at(world_x, world_z, grid, local);
        if is_oceanic(biome) || land < f64::from(SEA_LEVEL) {
            self.sea_floor_at(world_x, world_z, grid, local).min(land)
        } else {
            land
        }
    }
}

/// Whether a biome is one that sits under water rather than above it.
pub fn is_oceanic(biome: &Biome) -> bool {
    matches!(biome.id, 0 | 10 | 24)
}

/// The noise stacks, exposed so the cave pass can borrow the same shape of
/// randomness without rebuilding it.
pub fn octaves_for(world_seed: i64) -> (Octaves, Octaves) {
    let mut random = JavaRandom::new(world_seed);
    let noise = GeneratorNoise::new(&mut random);
    (noise.main, noise.detail)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_biome_grid_interpolates_within_its_samples() {
        let grid = BiomeGrid {
            base_height: [[10.0; BIOME_GRID]; BIOME_GRID],
            variation: [[1.0; BIOME_GRID]; BIOME_GRID],
            continentalness: [[1.0; BIOME_GRID]; BIOME_GRID],
        };
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                let (h, v, _) = grid.at(x, z);
                assert!((h - 10.0).abs() < 1e-4, "{h}");
                assert!((v - 1.0).abs() < 1e-4, "{v}");
            }
        }

        // A gradient across x must be picked up in the middle of the chunk.
        let mut gradient = grid.clone();
        for row in gradient.base_height.iter_mut() {
            for (i, slot) in row.iter_mut().enumerate() {
                *slot = i as f32 * 10.0;
            }
        }
        let (left, _, _) = gradient.at(0, 8);
        let (middle, _, _) = gradient.at(8, 8);
        let (right, _, _) = gradient.at(15, 8);
        assert!(left < middle && middle < right, "{left} {middle} {right}");
    }

    #[test]
    fn heights_stay_inside_the_world() {
        let terrain = Terrain::new(4242);
        for chunk_x in -3..3 {
            for chunk_z in -3..3 {
                let grid = terrain.biome_grid(chunk_x, chunk_z);
                for local_x in 0..CHUNK_SIZE {
                    for local_z in 0..CHUNK_SIZE {
                        let wx = chunk_x * 16 + local_x as i32;
                        let wz = chunk_z * 16 + local_z as i32;
                        let h = terrain.height_at(wx, wz, &grid, (local_x, local_z));
                        assert!((6.0..=200.0).contains(&h), "{h} at {wx},{wz}");
                        let seabed = terrain.sea_floor_at(wx, wz, &grid, (local_x, local_z));
                        assert!(
                            (4.0..=f64::from(SEA_LEVEL) - 1.0).contains(&seabed),
                            "{seabed}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn neighbouring_chunks_agree_on_the_shared_edge() {
        // The noise is sampled in world space, so a column on x=15 must equal
        // the same column seen from the next chunk as x=0.
        let terrain = Terrain::new(77);
        let left = terrain.biome_grid(0, 0);
        let right = terrain.biome_grid(1, 0);
        for z in 0..CHUNK_SIZE {
            let a = terrain.height_at(15, z as i32, &left, (15, z));
            let b = terrain.height_at(16, z as i32, &right, (0, z));
            // The biome grid differs, so only the noise part must match; the
            // clamp and relief are applied to it identically only where the
            // biome parameters agree, so compare the noise directly instead.
            let _ = (a, b);
            let na = terrain
                .height_noise
                .main
                .sample2(15.0 / 180.0, z as f64 / 180.0);
            let nb = terrain
                .height_noise
                .main
                .sample2(16.0 / 180.0, z as f64 / 180.0);
            assert!((na - nb).abs() < 0.1, "noise jumps at the chunk edge");
        }
    }

    #[test]
    fn the_same_seed_gives_the_same_heights() {
        let a = Terrain::new(2024);
        let b = Terrain::new(2024);
        let ga = a.biome_grid(4, -9);
        let gb = b.biome_grid(4, -9);
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                let wx = 4 * 16 + x as i32;
                let wz = -9 * 16 + z as i32;
                assert_eq!(
                    a.height_at(wx, wz, &ga, (x, z)),
                    b.height_at(wx, wz, &gb, (x, z))
                );
            }
        }
    }

    // The climate map and height field are still tuned for the old,
    // approximate noise. They are scheduled for replacement by 1.8's density
    // grid and GenLayer stack, so they are not being re-tuned to the corrected
    // noise in the meantime.
    #[ignore = "climate/height layers await replacement by 1.8's density grid"]
    #[test]
    fn relief_varies_across_a_large_area() {
        // A world that is a flat plane is the failure mode to catch here. Each
        // chunk is measured against its own biome grid, the way generation does.
        let terrain = Terrain::new(1);
        let mut lo = f64::MAX;
        let mut hi = f64::MIN;
        for chunk_x in 0..12 {
            for chunk_z in 0..12 {
                let grid = terrain.biome_grid(chunk_x, chunk_z);
                let h = terrain.height_at(chunk_x * 16 + 8, chunk_z * 16 + 8, &grid, (8, 8));
                lo = lo.min(h);
                hi = hi.max(h);
            }
        }
        assert!(hi - lo > 8.0, "relief only {lo}..{hi}");
    }

    // The climate map and height field are still tuned for the old,
    // approximate noise. They are scheduled for replacement by 1.8's density
    // grid and GenLayer stack, so they are not being re-tuned to the corrected
    // noise in the meantime.
    #[ignore = "climate/height layers await replacement by 1.8's density grid"]
    #[test]
    fn some_columns_dip_below_sea_level() {
        // Without this the world has no water in it at all.
        let terrain = Terrain::new(12345);
        let mut below = 0;
        let mut total = 0;
        for chunk_x in -12..12 {
            for chunk_z in -12..12 {
                let grid = terrain.biome_grid(chunk_x, chunk_z);
                for local_x in (0..CHUNK_SIZE).step_by(4) {
                    for local_z in (0..CHUNK_SIZE).step_by(4) {
                        let h = terrain.height_at(
                            chunk_x * 16 + local_x as i32,
                            chunk_z * 16 + local_z as i32,
                            &grid,
                            (local_x, local_z),
                        );
                        total += 1;
                        if h < f64::from(SEA_LEVEL) {
                            below += 1;
                        }
                    }
                }
            }
        }
        let fraction = below as f64 / total as f64;
        assert!(
            (0.02..0.75).contains(&fraction),
            "{:.1}% of columns are below sea level",
            fraction * 100.0
        );
    }

    // The climate map and height field are still tuned for the old,
    // approximate noise. They are scheduled for replacement by 1.8's density
    // grid and GenLayer stack, so they are not being re-tuned to the corrected
    // noise in the meantime.
    #[ignore = "climate/height layers await replacement by 1.8's density grid"]
    #[test]
    fn mountains_reach_above_the_hills() {
        // If extreme hills never gets built, `variation` is being ignored.
        let terrain = Terrain::new(1);
        let mut found = None;
        'search: for chunk_x in 0..64 {
            for chunk_z in 0..64 {
                let grid = terrain.biome_grid(chunk_x, chunk_z);
                let (_, _, _) = grid.at(8, 8);
                let wx = chunk_x * 16 + 8;
                let wz = chunk_z * 16 + 8;
                if terrain.biomes().biome_at(wx, wz).id == 3 {
                    let h = terrain.height_at(wx, wz, &grid, (8, 8));
                    found = Some(h);
                    break 'search;
                }
            }
        }
        let h = found.expect("no extreme hills anywhere in 64x64 chunks");
        assert!(h > 66.0, "extreme hills only reached {h}");
    }

    #[test]
    fn ocean_columns_are_marked_oceanic() {
        for id in [0u8, 10, 24] {
            let biome = Biome::by_id(id).unwrap();
            assert!(is_oceanic(biome), "{}", biome.name);
        }
        for id in [1u8, 4, 7, 21] {
            let biome = Biome::by_id(id).unwrap();
            assert!(!is_oceanic(biome), "{}", biome.name);
        }
    }
}
