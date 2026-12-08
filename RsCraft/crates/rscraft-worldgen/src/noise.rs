//! Perlin noise and its octave stack, built in vanilla's order.
//!
//! # What is matched
//!
//! Two things decide a 1.8 world more than anything else: the sequence the
//! `java.util.Random` is consumed in, and the permutation tables it seeds.
//! Vanilla builds every `NoiseGeneratorOctaves` in one fixed order from one
//! `Random(worldSeed)`, and each octave inside it costs exactly three
//! `nextDouble()` calls for the per-generator offset plus 256 shuffles driven
//! by `nextInt(bound)`. [`Octaves::new`] reproduces that pattern and
//! [`GeneratorNoise::new`] reproduces the call order across the whole set, so
//! the *shape* of the randomness is vanilla's even where a formula below is an
//! approximation.
//!
//! # What is not
//!
//! The interpolation itself is Ken Perlin's improved noise, implemented from
//! the published algorithm: a 512-entry doubled permutation, the 12 direction
//! vectors, and the `6t^5 - 15t^4 + 10t^3` fade curve. Minecraft's own
//! implementation is a variant of this with its own gradient-selection
//! arithmetic; it is **not** copied here and the exact matches are unverified.
//! See `UNVERIFIED.md`.

use crate::random::JavaRandom;

/// Perlin's fade curve: `6t^5 - 15t^4 + 10t^3`.
#[inline]
fn fade(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

#[inline]
fn lerp(t: f64, a: f64, b: f64) -> f64 {
    a + t * (b - a)
}

/// Dot product with one of Perlin's 12 edge vectors of a cube.
#[inline]
fn grad(hash: u8, x: f64, y: f64, z: f64) -> f64 {
    match hash % 12 {
        0 => x + y,
        1 => -x + y,
        2 => x - y,
        3 => -x - y,
        4 => x + z,
        5 => -x + z,
        6 => x - z,
        7 => -x - z,
        8 => y + z,
        9 => -y + z,
        10 => y - z,
        _ => -y - z,
    }
}

/// One Perlin generator: a doubled permutation table and an offset.
///
/// The offset matters: vanilla picks `nextDouble() * 256` for each axis, so a
/// world's terrain is not centred on the origin and two seeds with the same
/// permutation still differ.
#[derive(Clone)]
pub struct Perlin {
    /// 256 entries written twice, so index arithmetic never wraps explicitly.
    perm: [u8; 512],
    x_offset: f64,
    y_offset: f64,
    z_offset: f64,
}

impl Perlin {
    /// Builds one generator, consuming the exact calls vanilla does:
    /// `nextDouble()` three times, then 256 Fisher–Yates shuffles.
    ///
    /// The shuffle loop is `for i in 0..256 { j = nextInt(256 - i) + i }`, so the
    /// bound shrinks each time and the number of rejected draws varies — which
    /// is why the state after construction is sensitive to the whole loop.
    pub fn new(random: &mut JavaRandom) -> Self {
        let x_offset = random.next_double() * 256.0;
        let y_offset = random.next_double() * 256.0;
        let z_offset = random.next_double() * 256.0;

        let mut table = [0u8; 256];
        for (i, slot) in table.iter_mut().enumerate() {
            *slot = i as u8;
        }
        for i in 0..256usize {
            let bound = (256 - i) as i32;
            let j = random.next_int_bound(bound) as usize + i;
            table.swap(i, j);
        }

        let mut perm = [0u8; 512];
        for (i, slot) in perm.iter_mut().enumerate() {
            *slot = table[i & 255];
        }

        Self {
            perm,
            x_offset,
            y_offset,
            z_offset,
        }
    }

    /// 3D noise at `(x, y, z)`, in roughly `[-1, 1]`.
    pub fn noise3(&self, x: f64, y: f64, z: f64) -> f64 {
        let x = x + self.x_offset;
        let y = y + self.y_offset;
        let z = z + self.z_offset;

        let xi = x.floor();
        let yi = y.floor();
        let zi = z.floor();
        let (fx, fy, fz) = (x - xi, y - yi, z - zi);

        // Wrap the integer lattice into the 256-entry table.
        let a = (xi as i64 & 255) as usize;
        let b = (yi as i64 & 255) as usize;
        let c = (zi as i64 & 255) as usize;
        let (a1, b1, c1) = ((a + 1) & 255, (b + 1) & 255, (c + 1) & 255);

        // Eight corners: perm[x] + y, then + z, then the gradient index.
        let p = |i: usize, j: usize, k: usize| {
            self.perm[self.perm[self.perm[i] as usize + j] as usize + k]
        };

        let u = fade(fx);
        let v = fade(fy);
        let w = fade(fz);

        let x00 = lerp(
            u,
            grad(p(a, b, c), fx, fy, fz),
            grad(p(a1, b, c), fx - 1.0, fy, fz),
        );
        let x10 = lerp(
            u,
            grad(p(a, b1, c), fx, fy - 1.0, fz),
            grad(p(a1, b1, c), fx - 1.0, fy - 1.0, fz),
        );
        let x01 = lerp(
            u,
            grad(p(a, b, c1), fx, fy, fz - 1.0),
            grad(p(a1, b, c1), fx - 1.0, fy, fz - 1.0),
        );
        let x11 = lerp(
            u,
            grad(p(a, b1, c1), fx, fy - 1.0, fz - 1.0),
            grad(p(a1, b1, c1), fx - 1.0, fy - 1.0, fz - 1.0),
        );

        lerp(w, lerp(v, x00, x10), lerp(v, x01, x11))
    }

    /// 2D noise, used for climate maps and biome shaping.
    ///
    /// This is [`Perlin::noise3`] sampled on the plane `z = 0` through the
    /// generator's own z offset, which keeps one permutation table serving both
    /// uses.
    pub fn noise2(&self, x: f64, y: f64) -> f64 {
        self.noise3(x, y, 0.0)
    }
}

/// Vanilla's `NoiseGeneratorOctaves`: several Perlin generators stacked, each
/// twice the frequency and half the amplitude of the one before.
#[derive(Clone)]
pub struct Octaves {
    generators: Vec<Perlin>,
}

impl Octaves {
    /// Builds `count` generators from one `Random`, consuming it in order.
    ///
    /// `count` is the octave count vanilla declares per generator: 16 for the
    /// main density noise, 16 for the lower-limit noise, 8 for the upper-limit
    /// noise, 10 for the biome-weight noise, and so on.
    pub fn new(random: &mut JavaRandom, count: usize) -> Self {
        let generators = (0..count).map(|_| Perlin::new(random)).collect();
        Self { generators }
    }

    pub fn octave_count(&self) -> usize {
        self.generators.len()
    }

    /// The sum over octaves of `noise(f * x, f * y, f * z) * a`, where `f`
    /// doubles and `a` halves each octave.
    pub fn noise3(&self, x: f64, y: f64, z: f64) -> f64 {
        let mut total = 0.0;
        let mut amplitude = 1.0;
        let mut frequency = 1.0;
        for generator in &self.generators {
            total += generator.noise3(x * frequency, y * frequency, z * frequency) * amplitude;
            frequency *= 2.0;
            amplitude *= 0.5;
        }
        total
    }

    /// The 2D counterpart of [`Octaves::noise3`].
    pub fn noise2(&self, x: f64, y: f64) -> f64 {
        let mut total = 0.0;
        let mut amplitude = 1.0;
        let mut frequency = 1.0;
        for generator in &self.generators {
            total += generator.noise2(x * frequency, y * frequency) * amplitude;
            frequency *= 2.0;
            amplitude *= 0.5;
        }
        total
    }

    /// Fills a grid with 3D noise, the way vanilla asks for a whole chunk's
    /// worth of samples at once. Iteration order is x, z, y so the writes are
    /// contiguous in the caller's `u16`-style layout.
    pub fn fill3(&self, out: &mut [f64], origin: [i32; 3], size: [usize; 3], scale: [f64; 3]) {
        let [ox, oy, oz] = origin;
        let [sx, sy, sz] = size;
        debug_assert_eq!(out.len(), sx * sy * sz);
        let mut i = 0;
        for x in 0..sx {
            let wx = (ox + x as i32) as f64 * scale[0];
            for z in 0..sz {
                let wz = (oz + z as i32) as f64 * scale[2];
                for y in 0..sy {
                    let wy = (oy + y as i32) as f64 * scale[1];
                    out[i] = self.noise3(wx, wy, wz);
                    i += 1;
                }
            }
        }
    }
}

/// The fixed set of noise generators vanilla builds from one `Random(worldSeed)`,
/// in declaration order.
///
/// Vanilla constructs these in this exact order inside the chunk provider, and
/// because they all draw from the same `Random`, changing the order or the octave
/// count of any one of them changes every generator after it. The counts are the
/// ones 1.8 declares. Names are descriptive; vanilla's are `noiseGen1`..`noiseGen7`
/// plus `field_147425_x` and `mobSpawnerNoise`.
#[derive(Clone)]
pub struct GeneratorNoise {
    /// 16 octaves: the main density field.
    pub main: Octaves,
    /// 16 octaves: the lower-limit field.
    pub lower_limit: Octaves,
    /// 8 octaves: the upper-limit field.
    pub upper_limit: Octaves,
    /// 4 octaves: surface / beach shaping.
    pub surface: Octaves,
    /// 4 octaves: biome depth and scale variation.
    pub biome_depth: Octaves,
    /// 10 octaves: height variation.
    pub height: Octaves,
    /// 16 octaves: fine detail.
    pub detail: Octaves,
    /// 10 octaves: the extra field 1.8 added for its coordinate scale.
    pub scale: Octaves,
}

impl GeneratorNoise {
    /// Consumes `random` in vanilla's construction order.
    pub fn new(random: &mut JavaRandom) -> Self {
        let main = Octaves::new(random, 16);
        let lower_limit = Octaves::new(random, 16);
        let upper_limit = Octaves::new(random, 8);
        let surface = Octaves::new(random, 4);
        let biome_depth = Octaves::new(random, 4);
        let height = Octaves::new(random, 10);
        let detail = Octaves::new(random, 16);
        let scale = Octaves::new(random, 10);
        Self {
            main,
            lower_limit,
            upper_limit,
            surface,
            biome_depth,
            height,
            detail,
            scale,
        }
    }

    /// Total Perlins built, i.e. the number of permutation tables the seed has
    /// paid for.
    pub fn generator_count(&self) -> usize {
        [
            &self.main,
            &self.lower_limit,
            &self.upper_limit,
            &self.surface,
            &self.biome_depth,
            &self.height,
            &self.detail,
            &self.scale,
        ]
        .iter()
        .map(|o| o.octave_count())
        .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_stays_in_a_sane_band() {
        let mut r = JavaRandom::new(1);
        let n = Octaves::new(&mut r, 16);
        let mut lo = f64::MAX;
        let mut hi = f64::MIN;
        for i in 0..2000 {
            let v = n.noise3(i as f64 * 0.37, i as f64 * 0.11, i as f64 * 0.53);
            lo = lo.min(v);
            hi = hi.max(v);
        }
        assert!(lo > -3.0 && hi < 3.0, "range {lo}..{hi}");
        // Octaves sum to about twice the first octave's amplitude, so this
        // should not collapse to nothing.
        assert!(hi - lo > 0.5, "range {lo}..{hi}");
    }

    #[test]
    fn the_same_seed_gives_the_same_noise() {
        let mut a = JavaRandom::new(424242);
        let mut b = JavaRandom::new(424242);
        let na = Octaves::new(&mut a, 8);
        let nb = Octaves::new(&mut b, 8);
        for i in 0..64 {
            let (x, y, z) = (i as f64, i as f64 * 2.0, i as f64 * 0.5);
            assert_eq!(na.noise3(x, y, z), nb.noise3(x, y, z));
        }
    }

    #[test]
    fn different_seeds_differ() {
        let mut a = JavaRandom::new(1);
        let mut b = JavaRandom::new(2);
        let na = Octaves::new(&mut a, 4);
        let nb = Octaves::new(&mut b, 4);
        let mut differences = 0;
        for i in 0..64 {
            let x = i as f64 * 3.7;
            if (na.noise3(x, 0.0, 0.0) - nb.noise3(x, 0.0, 0.0)).abs() > 1e-9 {
                differences += 1;
            }
        }
        assert!(differences > 60, "{differences} of 64");
    }

    #[test]
    fn the_octave_stack_consumes_its_share_of_the_generator() {
        // 16 octaves: 16 * (3 doubles + 256 shuffles), never a fixed number of
        // raw draws because the bound shrinks.
        let mut r = JavaRandom::new(7);
        let before = r.state();
        let _ = Octaves::new(&mut r, 16);
        assert_ne!(before, r.state());

        let mut r2 = JavaRandom::new(7);
        let _ = Octaves::new(&mut r2, 1);
        let one_octave = r2.state();
        let mut r3 = JavaRandom::new(7);
        let _ = Octaves::new(&mut r3, 2);
        // Two octaves must consume more than one.
        assert_ne!(one_octave, r3.state());
    }

    #[test]
    fn a_generator_set_costs_the_documented_number_of_tables() {
        let mut r = JavaRandom::new(0);
        let set = GeneratorNoise::new(&mut r);
        // 16 + 16 + 8 + 4 + 4 + 10 + 16 + 10
        assert_eq!(set.generator_count(), 84);
    }

    #[test]
    fn the_first_octave_of_a_set_matches_a_standalone_one() {
        // The first Octaves built from a seed must be identical whether or not
        // the rest of the set is built afterwards: noise is consumed in order.
        let mut a = JavaRandom::new(1234);
        let set = GeneratorNoise::new(&mut a);
        let mut b = JavaRandom::new(1234);
        let alone = Octaves::new(&mut b, 16);
        for i in 0..32 {
            let x = i as f64 * 1.3;
            assert_eq!(set.main.noise3(x, 0.0, 0.0), alone.noise3(x, 0.0, 0.0));
        }
    }

    #[test]
    fn noise_is_continuous_across_integer_lattice_points() {
        // A small step must produce a small change: a broken permutation or
        // fade curve shows up as a jump at the lattice.
        let mut r = JavaRandom::new(5);
        let n = Octaves::new(&mut r, 1);
        let mut previous = n.noise3(0.0, 0.0, 0.0);
        let mut x = 0.0;
        while x < 8.0 {
            x += 0.01;
            let current = n.noise3(x, 0.0, 0.0);
            assert!((current - previous).abs() < 0.2, "jump at x={x}");
            previous = current;
        }
    }

    #[test]
    fn fill3_lays_out_x_then_z_then_y() {
        let mut r = JavaRandom::new(9);
        let n = Octaves::new(&mut r, 2);
        let mut out = [0.0f64; 2 * 3 * 2];
        n.fill3(&mut out, [0, 0, 0], [2, 3, 2], [1.0, 1.0, 1.0]);
        let mut i = 0;
        for x in 0..2 {
            for z in 0..2 {
                for y in 0..3 {
                    assert_eq!(
                        out[i],
                        n.noise3(x as f64, y as f64, z as f64),
                        "x={x} y={y} z={z}"
                    );
                    i += 1;
                }
            }
        }
    }
}
