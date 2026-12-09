//! 1.8.9's terrain density field: `ChunkProviderGenerate.func_147423_a`, the
//! 5x33x5 grid it fills, and the interpolation from that grid to blocks.
//!
//! Everything here is transcribed from the decompiled class and checked against its
//! bytecode; the constants below are the defaults `ChunkProviderSettings` reports
//! for a normal world rather than numbers chosen to look right.
//!
//! Not modelled, on purpose: caves, ravines, the biome surface layers and populate.
//! Those move blocks after this pass runs, so comparing against a real world can only
//! expect this pass's stone and water to survive where nothing later touched them.

use crate::noise::Octaves;
use crate::random::JavaRandom;
use crate::{SEA_LEVEL, WORLD_HEIGHT};

/// `coordinateScale` and `heightScale`, both 684.412 by default.
const COORDINATE_SCALE: f64 = 684.412;
/// `mainNoiseScaleX` and `mainNoiseScaleZ`.
const MAIN_NOISE_HORIZONTAL: f64 = 80.0;
/// `mainNoiseScaleY`.
const MAIN_NOISE_VERTICAL: f64 = 160.0;
/// `upperLimitScale`.
const UPPER_LIMIT: f64 = 512.0;
/// `lowerLimitScale`.
const LOWER_LIMIT: f64 = 512.0;
/// `depthNoiseScaleX` and `depthNoiseScaleZ`.
const DEPTH_NOISE_SCALE: f64 = 200.0;
/// `heightStretch`.
const HEIGHT_STRETCH: f64 = 8.5;
/// `stretchY`.
const STRETCH_Y: f64 = 12.0;

/// Cells in the density grid: 5 x 33 x 5.
pub const FIELD_LEN: usize = 5 * 33 * 5;

/// `rootHeight` (`field_76748_D`) and `heightVariation` (`field_76749_E`) per biome,
/// read off the real `BiomeGenBase` subclass constructors.
static BIOME_HEIGHT: [(i32, f32, f32); 61] = [
    (0, -1.000, 0.100),
    (1, 0.125, 0.050),
    (2, 0.125, 0.050),
    (3, 1.000, 0.500),
    (4, 0.100, 0.200),
    (5, 0.200, 0.200),
    (6, -0.200, 0.100),
    (7, -0.500, 0.000),
    (8, 0.100, 0.200),
    (9, 0.100, 0.200),
    (10, -1.000, 0.100),
    (11, -0.500, 0.000),
    (12, 0.125, 0.050),
    (13, 0.450, 0.300),
    (14, 0.200, 0.300),
    (15, 0.000, 0.025),
    (16, 0.000, 0.025),
    (17, 0.450, 0.300),
    (18, 0.450, 0.300),
    (19, 0.450, 0.300),
    (20, 0.800, 0.300),
    (21, 0.100, 0.200),
    (22, 0.450, 0.300),
    (23, 0.100, 0.200),
    (24, -1.800, 0.100),
    (25, 0.100, 0.800),
    (26, 0.000, 0.025),
    (27, 0.100, 0.200),
    (28, 0.450, 0.300),
    (29, 0.100, 0.200),
    (30, 0.200, 0.200),
    (31, 0.450, 0.300),
    (32, 0.200, 0.200),
    (33, 0.450, 0.300),
    (34, 1.000, 0.500),
    (35, 0.125, 0.050),
    (36, 1.500, 0.025),
    (37, 0.100, 0.200),
    (38, 1.500, 0.025),
    (39, 1.500, 0.025),
    (129, 0.125, 0.050),
    (130, 0.225, 0.250),
    (131, 1.000, 0.500),
    (132, 0.100, 0.400),
    (133, 0.300, 0.400),
    (134, -0.100, 0.300),
    (140, 0.425, 0.450),
    (149, 0.200, 0.400),
    (151, 0.200, 0.400),
    (155, 0.200, 0.400),
    (156, 0.550, 0.500),
    (157, 0.200, 0.400),
    (158, 0.300, 0.400),
    (160, 0.200, 0.200),
    (161, 0.200, 0.200),
    (162, 1.000, 0.500),
    (163, 0.362, 1.225),
    (164, 1.050, 1.213),
    (165, 0.100, 0.200),
    (166, 0.450, 0.300),
    (167, 0.450, 0.300),
];

fn biome_height(id: i32) -> (f32, f32) {
    BIOME_HEIGHT
        .iter()
        .find(|(biome, _, _)| *biome == id)
        .map(|(_, root, variation)| (*root, *variation))
        .unwrap_or((0.1, 0.2))
}

/// The 5x5 kernel `field_147433_r`: `10 / sqrt(dx^2 + dz^2 + 0.2)`.
fn biome_weights() -> [f32; 25] {
    let mut weights = [0.0f32; 25];
    for dx in -2i32..=2 {
        for dz in -2i32..=2 {
            // Java computes this as (float) Math.sqrt(double), so the square root is
            // taken in double precision and then rounded once.
            let distance = f64::from(dx * dx + dz * dz) + 0.2;
            weights[(dx + 2 + (dz + 2) * 5) as usize] = (10.0 / distance.sqrt()) as f32;
        }
    }
    weights
}

/// `MathHelper.func_151238_b`: lerp from `a` to `b` by `t`, with the ends returned
/// outright rather than extrapolating.
fn lerp_clamped(a: f64, b: f64, t: f64) -> f64 {
    if t < 0.0 {
        a
    } else if t > 1.0 {
        b
    } else {
        a + (b - a) * t
    }
}
/// The terrain noise, in vanilla's construction order.
///
/// The order matters: all seven come from one `java.util.Random`, so building them
/// in a different order yields a different world. Two of them are never sampled by
/// the density field but still have to be constructed to keep the stream in step.
pub struct DensityField {
    main_a: Octaves,
    main_b: Octaves,
    pirate: Octaves,
    _perlin_four: Octaves,
    _octaves_ten: Octaves,
    depth: Octaves,
    _octaves_eight: Octaves,
    weights: [f32; 25],
    depth_noise: [f64; 25],
    main_a_out: [f64; FIELD_LEN],
    main_b_out: [f64; FIELD_LEN],
    pirate_out: [f64; FIELD_LEN],
    /// `field_147434_q`, the 5x33x5 field itself, laid out `[x][z][y]`.
    field: [f64; FIELD_LEN],
    /// Intermediates for cell (0,0) of the last [`DensityField::initialize`], kept so
    /// verification can compare one expression at a time instead of diffing the whole
    /// field.
    cell: CellDiagnostics,
}

/// The values [`DensityField`] computes for cell (0,0) on its way to the field.
#[derive(Debug, Clone, Copy, Default)]
pub struct CellDiagnostics {
    /// `field_147433_r` weights summed over the 5x5 neighbourhood.
    pub weight_sum: f32,
    /// The weighted root-height sum after `(x * 4 - 1) / 8`.
    pub base_sum: f32,
    /// The weighted height-variation sum after `x * 0.9 + 0.1`.
    pub variation_sum: f32,
    /// `depthNoise / 8000` before the shaping curve.
    pub depth: f64,
    /// Base height after the depth term, used to place the column.
    pub base_after: f64,
    /// Height variation as a double, the divisor of the y distance.
    pub variation_after: f64,
    /// The y at which the distance term is zero.
    pub pivot: f64,
}

impl DensityField {
    pub fn new(seed: i64) -> Self {
        let mut random = JavaRandom::new(seed);
        let main_a = Octaves::new(&mut random, 16);
        let main_b = Octaves::new(&mut random, 16);
        let pirate = Octaves::new(&mut random, 8);
        let perlin_four = Octaves::new(&mut random, 4);
        let octaves_ten = Octaves::new(&mut random, 10);
        let depth = Octaves::new(&mut random, 16);
        let octaves_eight = Octaves::new(&mut random, 8);
        Self {
            main_a,
            main_b,
            pirate,
            _perlin_four: perlin_four,
            _octaves_ten: octaves_ten,
            depth,
            _octaves_eight: octaves_eight,
            weights: biome_weights(),
            depth_noise: [0.0; 25],
            main_a_out: [0.0; FIELD_LEN],
            main_b_out: [0.0; FIELD_LEN],
            pirate_out: [0.0; FIELD_LEN],
            field: [0.0; FIELD_LEN],
            cell: CellDiagnostics::default(),
        }
    }

    /// The intermediates for cell (0,0) of the last [`DensityField::initialize`].
    pub fn cell_diagnostics(&self) -> CellDiagnostics {
        self.cell
    }

    /// `func_147423_a`: fills the 5x33x5 field for a chunk.
    ///
    /// `biomes` is the 10x10 grid `WorldChunkManager` returns for
    /// `(chunkX * 4 - 2, chunkZ * 4 - 2)`, i.e. the 1:4 biome layer.
    pub fn initialize(&mut self, chunk_x: i32, chunk_z: i32, biomes: &[i32; 100]) {
        let block_x = chunk_x * 4;
        let block_z = chunk_z * 4;

        self.depth.fill(
            &mut self.depth_noise,
            block_x,
            10,
            block_z,
            5,
            1,
            5,
            DEPTH_NOISE_SCALE,
            1.0,
            DEPTH_NOISE_SCALE,
        );
        self.pirate.fill(
            &mut self.pirate_out,
            block_x,
            0,
            block_z,
            5,
            33,
            5,
            COORDINATE_SCALE / MAIN_NOISE_HORIZONTAL,
            COORDINATE_SCALE / MAIN_NOISE_VERTICAL,
            COORDINATE_SCALE / MAIN_NOISE_HORIZONTAL,
        );
        self.main_a.fill(
            &mut self.main_a_out,
            block_x,
            0,
            block_z,
            5,
            33,
            5,
            COORDINATE_SCALE,
            COORDINATE_SCALE,
            COORDINATE_SCALE,
        );
        self.main_b.fill(
            &mut self.main_b_out,
            block_x,
            0,
            block_z,
            5,
            33,
            5,
            COORDINATE_SCALE,
            COORDINATE_SCALE,
            COORDINATE_SCALE,
        );

        let mut index = 0usize;
        let mut depth_index = 0usize;
        for i in 0..5i32 {
            for j in 0..5i32 {
                let centre_root = biome_height(biomes[(i + 2 + (j + 2) * 10) as usize]).0;
                let mut variation_sum = 0.0f32;
                let mut base_sum = 0.0f32;
                let mut weight_sum = 0.0f32;

                for dx in -2i32..=2 {
                    for dz in -2i32..=2 {
                        let id = biomes[(i + dx + 2 + (j + dz + 2) * 10) as usize];
                        let (root, variation) = biome_height(id);
                        // baseSize 0 and stretchZ 1, so base is rootHeight; baseHeightAdd
                        // 0 and heightVarScale 1, so variation is heightVariation.
                        let base = root;
                        let mut weight =
                            self.weights[(dx + 2 + (dz + 2) * 5) as usize] / (base + 2.0);
                        if root > centre_root {
                            weight /= 2.0;
                        }
                        variation_sum += variation * weight;
                        base_sum += base * weight;
                        weight_sum += weight;
                    }
                }

                variation_sum /= weight_sum;
                base_sum /= weight_sum;
                variation_sum = variation_sum * 0.9 + 0.1;
                base_sum = (base_sum * 4.0 - 1.0) / 8.0;

                let mut depth = self.depth_noise[depth_index] / 8000.0;
                if depth < 0.0 {
                    depth = -depth * 0.3;
                }
                depth = depth * 3.0 - 2.0;
                if depth < 0.0 {
                    depth /= 2.0;
                    if depth < -1.0 {
                        depth = -1.0;
                    }
                    depth /= 1.4;
                    depth /= 2.0;
                } else {
                    if depth > 1.0 {
                        depth = 1.0;
                    }
                    depth /= 8.0;
                }
                depth_index += 1;

                let mut height = f64::from(base_sum);
                let variation = f64::from(variation_sum);
                height += depth * 0.2;
                height = height * HEIGHT_STRETCH / 8.0;
                let pivot = HEIGHT_STRETCH + height * 4.0;

                if i == 0 && j == 0 {
                    self.cell = CellDiagnostics {
                        weight_sum,
                        base_sum,
                        variation_sum,
                        depth: self.depth_noise[0] / 8000.0,
                        base_after: height,
                        variation_after: variation,
                        pivot,
                    };
                }

                for k in 0..33usize {
                    let mut distance =
                        (k as f64 - pivot) * STRETCH_Y * 128.0 / 256.0 / variation;
                    if distance < 0.0 {
                        distance *= 4.0;
                    }

                    let upper = self.main_a_out[index] / UPPER_LIMIT;
                    let lower = self.main_b_out[index] / LOWER_LIMIT;
                    let blend = (self.pirate_out[index] / 10.0 + 1.0) / 2.0;
                    let mut density = lerp_clamped(upper, lower, blend) - distance;

                    // Above y = 29 the field is pulled towards -10 over three cells,
                    // which is what seals the top of the world.
                    if k > 29 {
                        let pull = ((k - 29) as f32 / 3.0) as f64;
                        density = density * (1.0 - pull) + -10.0 * pull;
                    }

                    self.field[index] = density;
                    index += 1;
                }
            }
        }
    }

    /// The 5x33x5 field after [`DensityField::initialize`], laid out `[x][z][y]`.
    pub fn field(&self) -> &[f64; FIELD_LEN] {
        &self.field
    }

    /// Turns the field into stone and water, exactly as `func_180518_a` does.
    ///
    /// The interpolation is the real one, not an approximation: each 5x33x5 cell
    /// spans 4 x 8 x 4 blocks, interpolated linearly down to 0.25-block steps in x
    /// and z and 0.125 in y, and a block is stone where the density is positive and
    /// water below sea level where it is not.
    pub fn fill_terrain(&self, blocks: &mut [rscraft_world::block::Block]) {
        let field = &self.field;
        for i1 in 0..4usize {
            let left = i1 * 5;
            let right = (i1 + 1) * 5;
            for j1 in 0..4usize {
                let near = (left + j1) * 33;
                let far = (left + j1 + 1) * 33;
                let near_next = (right + j1) * 33;
                let far_next = (right + j1 + 1) * 33;

                for k1 in 0..32usize {
                    let step_y = 0.125;
                    let mut d1 = field[near + k1];
                    let mut d2 = field[far + k1];
                    let mut d3 = field[near_next + k1];
                    let mut d4 = field[far_next + k1];
                    let s1 = (field[near + k1 + 1] - d1) * step_y;
                    let s2 = (field[far + k1 + 1] - d2) * step_y;
                    let s3 = (field[near_next + k1 + 1] - d3) * step_y;
                    let s4 = (field[far_next + k1 + 1] - d4) * step_y;

                    for l1 in 0..8usize {
                        let y = k1 * 8 + l1;
                        let mut a = d1;
                        let mut b = d2;
                        let step_x = (d3 - d1) * 0.25;
                        let step_z = (d4 - d2) * 0.25;

                        for m1 in 0..4usize {
                            let step_inner = (b - a) * 0.25;
                            let mut value = a - step_inner;
                            for n1 in 0..4usize {
                                value += step_inner;
                                let x = i1 * 4 + m1;
                                let z = j1 * 4 + n1;
                                let index = (y << 8) | (z << 4) | x;
                                if value > 0.0 {
                                    blocks[index] = crate::blocks::STONE;
                                } else if y < SEA_LEVEL as usize {
                                    blocks[index] = crate::blocks::WATER;
                                }
                            }
                            a += step_x;
                            b += step_z;
                        }

                        d1 += s1;
                        d2 += s2;
                        d3 += s3;
                        d4 += s4;
                    }
                }
            }
        }
    }

}
