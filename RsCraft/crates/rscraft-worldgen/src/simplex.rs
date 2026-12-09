//! `NoiseGeneratorSimplex` and the `NoiseGeneratorPerlin` built on top of it.
//!
//! This is a different algorithm from the improved noise in [`crate::noise`], with
//! its own twelve-entry gradient table, its own permutation, three `nextDouble`
//! offsets and a 256-step shuffle. 1.8.9's surface stage uses it: `func_180517_a`
//! feeds a 4-octave perlin into `BiomeGenBase.func_180628_b` as the surface depth,
//! so the port has to be exact before any surface block can be trusted.
//!
//! Everything here is transcribed from bytecode, not from the decompiler, because
//! the decompiler renders the two octave constants of `func_151600_a` as the same
//! symbol. They are: `d1 *= amp` and `d0 *= 0.5`, with the scale `xs * d1 * d0` and
//! the amplitude `0.55 / d0`.

use crate::random::JavaRandom;

/// `field_151611_e`: the gradient table, twelve entries of three.
const GRADIENT: [[f64; 3]; 12] = [
    [1.0, 1.0, 0.0],
    [-1.0, 1.0, 0.0],
    [1.0, -1.0, 0.0],
    [-1.0, -1.0, 0.0],
    [1.0, 0.0, 1.0],
    [-1.0, 0.0, 1.0],
    [1.0, 0.0, -1.0],
    [-1.0, 0.0, -1.0],
    [0.0, 1.0, 1.0],
    [0.0, -1.0, 1.0],
    [0.0, 1.0, -1.0],
    [0.0, -1.0, -1.0],
];

/// `field_151614_a`, `Math.sqrt(3.0)`, as the JVM rounds it.
const SQRT3: f64 = 1.7320508075688772;
/// `field_151609_g`.
const STRETCH: f64 = 0.5 * (SQRT3 - 1.0);
/// `field_151615_h`.
const SQUISH: f64 = (3.0 - SQRT3) / 6.0;

/// `func_151607_a`: Java's `(int)` cast with the negative correction, i.e. floor.
fn floor_to_int(value: f64) -> i32 {
    let truncated = value as i32;
    if value < f64::from(truncated) {
        truncated - 1
    } else {
        truncated
    }
}

#[inline]
fn dot(gradient: [f64; 3], x: f64, y: f64) -> f64 {
    gradient[0] * x + gradient[1] * y
}

/// One `NoiseGeneratorSimplex`.
#[derive(Clone)]
pub struct Simplex {
    perm: [u8; 512],
    /// `field_151612_b`, which the fill uses for **z**.
    offset_b: f64,
    /// `field_151613_c`, which the fill uses for **x**. The names are swapped
    /// relative to how they are used; this mirrors the original.
    offset_c: f64,
    #[allow(dead_code)]
    offset_d: f64,
}

impl Simplex {
    /// Matches the constructor, including the order the three offsets are drawn in.
    pub fn new(random: &mut JavaRandom) -> Self {
        let offset_b = random.next_double() * 256.0;
        let offset_c = random.next_double() * 256.0;
        let offset_d = random.next_double() * 256.0;

        let mut perm = [0u8; 512];
        for (index, slot) in perm.iter_mut().take(256).enumerate() {
            *slot = index as u8;
        }
        for j in 0..256usize {
            let k = random.next_int_bound((256 - j) as i32) as usize + j;
            perm.swap(j, k);
            perm[j + 256] = perm[j];
        }

        Self {
            perm,
            offset_b,
            offset_c,
            offset_d,
        }
    }

    /// The three constructor offsets, for probing. Which of them goes to x and which
    /// to z is what the fill does, and getting that backwards changes every value.
    pub fn offsets(&self) -> (f64, f64, f64) {
        (self.offset_b, self.offset_c, self.offset_d)
    }

    /// `func_151605_a`: one sample of the two-dimensional noise.
    pub fn sample(&self, x: f64, y: f64) -> f64 {
        // The skew is (x + y) times the stretch factor. The decompiled listing shows
        // `(d0 + d0) * d0`, which is the decompiler collapsing the parameter reads
        // into the constant it had already named; the bytecode is `(x + y) * d0`.
        let skew = (x + y) * STRETCH;
        let i = floor_to_int(x + skew);
        let j = floor_to_int(y + skew);
        let unskew = (i + j) as f64 * SQUISH;
        let ox = f64::from(i) - unskew;
        let oy = f64::from(j) - unskew;
        let dx0 = x - ox;
        let dy0 = y - oy;
        let (i1, j1) = if dx0 > dy0 { (1, 0) } else { (0, 1) };

        let dx1 = dx0 - f64::from(i1) + SQUISH;
        let dy1 = dy0 - f64::from(j1) + SQUISH;
        let dx2 = dx0 - 1.0 + 2.0 * SQUISH;
        let dy2 = dy0 - 1.0 + 2.0 * SQUISH;

        let ii = (i & 0xFF) as usize;
        let jj = (j & 0xFF) as usize;
        let g0 = usize::from(self.perm[ii + usize::from(self.perm[jj])]) % 12;
        let g1 = usize::from(self.perm[ii + i1 as usize + usize::from(self.perm[jj + j1 as usize])])
            % 12;
        let g2 = usize::from(self.perm[ii + 1 + usize::from(self.perm[jj + 1])]) % 12;

        let mut total = 0.0;
        for (gradient, dx, dy) in [
            (GRADIENT[g0], dx0, dy0),
            (GRADIENT[g1], dx1, dy1),
            (GRADIENT[g2], dx2, dy2),
        ] {
            let attenuation = 0.5 - dx * dx - dy * dy;
            if attenuation >= 0.0 {
                let squared = attenuation * attenuation;
                total += squared * squared * dot(gradient, dx, dy);
            }
        }
        // Below zero the original adds nothing, which the loop above already does.
        70.0 * total
    }

    /// `func_151606_a`: fills a `sx` by `sz` slice, accumulating into `out`.
    ///
    /// Index order is x outer, z inner, and the offsets are crossed: `x` gets
    /// `offset_c` and `z` gets `offset_b`, exactly as the original does.
    #[allow(clippy::too_many_arguments)]
    pub fn fill(
        &self,
        out: &mut [f64],
        x: f64,
        z: f64,
        sx: usize,
        sz: usize,
        x_scale: f64,
        z_scale: f64,
        amplitude: f64,
    ) {
        debug_assert_eq!(out.len(), sx * sz);
        // The bytecode loops z outside and x inside, and crosses the offsets: the
        // first simplex coordinate comes from x and `field_151612_b`, the second from
        // z and `field_151613_c`. The output is therefore laid out `[z][x]`, which is
        // what `func_180517_a` reads back as `noise[z + x*16]`.
        let mut index = 0usize;
        for iz in 0..sz {
            let pz = (z + iz as f64) * z_scale + self.offset_c;
            for ix in 0..sx {
                let px = (x + ix as f64) * x_scale + self.offset_b;

                let skew = (px + pz) * STRETCH;
                let i = floor_to_int(px + skew);
                let j = floor_to_int(pz + skew);
                let unskew = (i + j) as f64 * SQUISH;
                let ox = f64::from(i) - unskew;
                let oy = f64::from(j) - unskew;
                let dx0 = px - ox;
                let dy0 = pz - oy;
                let (i1, j1) = if dx0 > dy0 { (1, 0) } else { (0, 1) };

                let dx1 = dx0 - f64::from(i1) + SQUISH;
                let dy1 = dy0 - f64::from(j1) + SQUISH;
                let dx2 = dx0 - 1.0 + 2.0 * SQUISH;
                let dy2 = dy0 - 1.0 + 2.0 * SQUISH;

                let ii = (i & 0xFF) as usize;
                let jj = (j & 0xFF) as usize;
                let g0 = usize::from(self.perm[ii + usize::from(self.perm[jj])]) % 12;
                let g1 =
                    usize::from(self.perm[ii + i1 as usize + usize::from(self.perm[jj + j1 as usize])])
                        % 12;
                let g2 = usize::from(self.perm[ii + 1 + usize::from(self.perm[jj + 1])]) % 12;

                let mut total = 0.0;
                for (gradient, dx, dy) in [
                    (GRADIENT[g0], dx0, dy0),
                    (GRADIENT[g1], dx1, dy1),
                    (GRADIENT[g2], dx2, dy2),
                ] {
                    let attenuation = 0.5 - dx * dx - dy * dy;
                    if attenuation >= 0.0 {
                        let squared = attenuation * attenuation;
                        total += squared * squared * dot(gradient, dx, dy);
                    }
                }
                out[index] += 70.0 * total * amplitude;
                index += 1;
            }
        }
    }
}

/// `NoiseGeneratorPerlin`: a stack of simplex generators.
pub struct Perlin {
    octaves: Vec<Simplex>,
}

impl Perlin {
    pub fn new(random: &mut JavaRandom, octaves: usize) -> Self {
        let mut generators = Vec::with_capacity(octaves);
        for _ in 0..octaves {
            generators.push(Simplex::new(random));
        }
        Self {
            octaves: generators,
        }
    }

    /// `func_151599_a`: the two-dimensional fill the surface stage calls.
    ///
    /// It forwards to `func_151600_a` with the last two arguments 1.0 and 0.5, which
    /// is why the loop below multiplies `d1` by 1.0 and `d0` by 0.5.
    #[allow(clippy::too_many_arguments)]
    pub fn fill(
        &self,
        out: &mut [f64],
        x: f64,
        z: f64,
        sx: usize,
        sz: usize,
        x_scale: f64,
        z_scale: f64,
        amplitude: f64,
    ) {
        debug_assert_eq!(out.len(), sx * sz);
        for slot in out.iter_mut() {
            *slot = 0.0;
        }
        let mut d0 = 1.0f64; // halved each octave
        let mut d1 = 1.0f64; // multiplied by the amplitude argument, i.e. 1.0
        for simplex in &self.octaves {
            simplex.fill(
                out,
                x,
                z,
                sx,
                sz,
                x_scale * d1 * d0,
                z_scale * d1 * d0,
                0.55 / d0,
            );
            d1 *= amplitude;
            d0 *= 0.5;
        }
    }

    /// `func_151601_a`: one point, which the perline above is not used for here but
    /// which keeps the port complete.
    pub fn sample(&self, x: f64, z: f64) -> f64 {
        let mut total = 0.0;
        let mut amplitude = 1.0;
        let mut frequency = 1.0;
        for simplex in &self.octaves {
            total += simplex.sample(x * frequency, z * frequency) / frequency;
            frequency /= 2.0;
            amplitude = amplitude;
        }
        total
    }
}
