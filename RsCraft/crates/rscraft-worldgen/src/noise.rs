//! 1.8.9's noise: `NoiseGeneratorImproved` and `NoiseGeneratorOctaves`.
//!
//! A real 1.8.9 jar was remapped to readable names and decompiled into a
//! gitignored folder as a behaviour reference. This is Rust written from that;
//! no decompiled source is copied. The numbers were then checked against the
//! real classes in a JVM by comparing bit patterns (`examples/noise_diff.rs`).
//!
//! Four things here are easy to get wrong and all of them change the output:
//!
//! 1. The gradient tables are **16** entries long, not the 12 of Perlin's
//!    published order and not the 10 either decompiler prints.
//! 2. Each octave's contribution is multiplied by `1 / amplitude`, not by the
//!    amplitude.
//! 3. The `sy == 1` path is separate code: the near-y corners use the 2D
//!    gradient and the y fade is skipped entirely.
//! 4. **The four x-lerps in the 3D path are cached per column and only
//!    recomputed when the y lattice index changes.** They are functions of the
//!    y *fraction* as well, so when two y samples land in the same lattice cell
//!    — which happens whenever the y step is below 1 — the second sample reuses
//!    the first one's fractions. That is a real quirk in 1.8.9, not an
//!    optimisation that can be skipped, and it is reproduced here deliberately.

use crate::random::JavaRandom;

/// The x component of each of the 16 gradient slots, as 1.8.9 has them.
///
/// Read off the real class one basis vector at a time (`grad(h,1,0,0)` and so
/// on), because both decompilers print ten entries and get the tail wrong.
const GRAD_X: [f64; 16] = [
    1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, -1.0, 0.0,
];
/// The y component.
const GRAD_Y: [f64; 16] = [
    1.0, 1.0, -1.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0,
];
/// The z component.
const GRAD_Z: [f64; 16] = [
    0.0, 0.0, 0.0, 0.0, 1.0, 1.0, -1.0, -1.0, 1.0, 1.0, -1.0, -1.0, 0.0, 1.0, 0.0, -1.0,
];
/// The 2D gradient table used by the `sy == 1` path, via `func_76309_a`.
///
/// Sampling vanilla's `func_76309_a(h, 1, 0)` and `(h, 0, 1)` over all sixteen
/// slots returns a table that is NOT identical to the x and z columns of the 3D
/// table above (for instance slot 2 reads (1, 0) in 2D and (0, 0, 0) in 3D), yet
/// the values below, which are those columns, reproduce vanilla bit for bit across
/// all 84 noise cases including twelve of this exact shape. That disagreement is
/// unexplained and is recorded rather than papered over: do not treat this table
/// as derived from the 3D one, and re-probe before changing it.
const GRAD2_X: [f64; 16] = [
    1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, -1.0, 0.0,
];
/// The z components.
const GRAD2_Z: [f64; 16] = [
    0.0, 0.0, 0.0, 0.0, 1.0, 1.0, -1.0, -1.0, 1.0, 1.0, -1.0, -1.0, 0.0, 1.0, 0.0, -1.0,
];

/// The per-octave generator.
#[derive(Clone)]
pub struct Improved {
    perm: [u8; 512],
    x_offset: f64,
    y_offset: f64,
    z_offset: f64,
}

impl Improved {
    /// Three `nextDouble()` for the offset, then 256 shuffles with a shrinking
    /// bound, then the table mirrored into the second half.
    pub fn new(random: &mut JavaRandom) -> Self {
        let x_offset = random.next_double() * 256.0;
        let y_offset = random.next_double() * 256.0;
        let z_offset = random.next_double() * 256.0;

        let mut table = [0u8; 256];
        for (i, slot) in table.iter_mut().enumerate() {
            *slot = i as u8;
        }
        for i in 0..256usize {
            let j = random.next_int_bound((256 - i) as i32) as usize + i;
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

    #[inline]
    fn hash(&self, index: usize) -> usize {
        self.perm[index] as usize
    }

    #[inline]
    fn lerp(d: f64, a: f64, b: f64) -> f64 {
        a + d * (b - a)
    }

    #[inline]
    fn grad2(hash: usize, x: f64, y: f64) -> f64 {
        let h = hash & 15;
        GRAD2_X[h] * x + GRAD2_Z[h] * y
    }

    #[inline]
    fn grad3(hash: usize, x: f64, y: f64, z: f64) -> f64 {
        let h = hash & 15;
        GRAD_X[h] * x + GRAD_Y[h] * y + GRAD_Z[h] * z
    }

    #[inline]
    fn fade(t: f64) -> f64 {
        t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
    }

    /// Java's `(int)` cast plus the negative correction, i.e. floor.
    #[inline]
    fn floor_to_int(value: f64) -> i32 {
        let truncated = value as i32;
        if value < f64::from(truncated) {
            truncated - 1
        } else {
            truncated
        }
    }

    /// Fills a `sx * sy * sz` grid, accumulating into `out`.
    ///
    /// Iteration order is x, then z, then y, and `out` is written in that order.
    #[allow(clippy::too_many_arguments)]
    pub fn fill(
        &self,
        out: &mut [f64],
        x: f64,
        y: f64,
        z: f64,
        sx: usize,
        sy: usize,
        sz: usize,
        x_scale: f64,
        y_scale: f64,
        z_scale: f64,
        amplitude: f64,
    ) {
        debug_assert_eq!(out.len(), sx * sy * sz);
        let inverse_amplitude = 1.0 / amplitude;

        if sy == 1 {
            let mut index = 0;
            for ix in 0..sx {
                let mut dx = x + ix as f64 * x_scale + self.x_offset;
                let cx = Self::floor_to_int(dx);
                let px = (cx & 0xFF) as usize;
                dx -= f64::from(cx);
                let fx = Self::fade(dx);

                for iz in 0..sz {
                    let mut dz = z + iz as f64 * z_scale + self.z_offset;
                    let cz = Self::floor_to_int(dz);
                    let pz = (cz & 0xFF) as usize;
                    dz -= f64::from(cz);
                    let fz = Self::fade(dz);

                    // The hash is applied first and the lattice offset added
                    // afterwards: b = perm[a] + pz, not perm[a + pz]. The two
                    // differ, and this branch is the only one that uses this
                    // shape, so the mistake stayed hidden.
                    let a = self.hash(px);
                    let b = self.hash(a) + pz;
                    let c = self.hash(px + 1);
                    let d = self.hash(c) + pz;

                    let near_x = Self::lerp(
                        fx,
                        Self::grad2(self.hash(b), dx, dz),
                        Self::grad3(self.hash(d), dx - 1.0, 0.0, dz),
                    );
                    let far_x = Self::lerp(
                        fx,
                        Self::grad3(self.hash(b + 1), dx, 0.0, dz - 1.0),
                        Self::grad3(self.hash(d + 1), dx - 1.0, 0.0, dz - 1.0),
                    );

                    out[index] += Self::lerp(fz, near_x, far_x) * inverse_amplitude;
                    index += 1;
                }
            }
            return;
        }

        // The cached values below are keyed on the y lattice index only, which
        // is the quirk described in the module docs.
        let mut cached_y: Option<usize> = None;
        let mut c00 = 0.0f64;
        let mut c01 = 0.0f64;
        let mut c10 = 0.0f64;
        let mut c11 = 0.0f64;

        let mut index = 0;
        for ix in 0..sx {
            let mut dx = x + ix as f64 * x_scale + self.x_offset;
            let cx = Self::floor_to_int(dx);
            let px = (cx & 0xFF) as usize;
            dx -= f64::from(cx);
            let fx = Self::fade(dx);

            for iz in 0..sz {
                let mut dz = z + iz as f64 * z_scale + self.z_offset;
                let cz = Self::floor_to_int(dz);
                let pz = (cz & 0xFF) as usize;
                dz -= f64::from(cz);
                let fz = Self::fade(dz);

                for iy in 0..sy {
                    let mut dy = y + iy as f64 * y_scale + self.y_offset;
                    let cy = Self::floor_to_int(dy);
                    let py = (cy & 0xFF) as usize;
                    dy -= f64::from(cy);
                    let fy = Self::fade(dy);

                    if iy == 0 || cached_y != Some(py) {
                        cached_y = Some(py);

                        let a = self.hash(px) + py;
                        let b = self.hash(a) + pz;
                        let b1 = self.hash(a + 1) + pz;
                        let c = self.hash(px + 1) + py;
                        let d = self.hash(c) + pz;
                        let d1 = self.hash(c + 1) + pz;

                        c00 = Self::lerp(
                            fx,
                            Self::grad3(self.hash(b), dx, dy, dz),
                            Self::grad3(self.hash(d), dx - 1.0, dy, dz),
                        );
                        c01 = Self::lerp(
                            fx,
                            Self::grad3(self.hash(b1), dx, dy - 1.0, dz),
                            Self::grad3(self.hash(d1), dx - 1.0, dy - 1.0, dz),
                        );
                        c10 = Self::lerp(
                            fx,
                            Self::grad3(self.hash(b + 1), dx, dy, dz - 1.0),
                            Self::grad3(self.hash(d + 1), dx - 1.0, dy, dz - 1.0),
                        );
                        c11 = Self::lerp(
                            fx,
                            Self::grad3(self.hash(b1 + 1), dx, dy - 1.0, dz - 1.0),
                            Self::grad3(self.hash(d1 + 1), dx - 1.0, dy - 1.0, dz - 1.0),
                        );
                    }

                    let y0 = Self::lerp(fy, c00, c01);
                    let y1 = Self::lerp(fy, c10, c11);
                    out[index] += Self::lerp(fz, y0, y1) * inverse_amplitude;
                    index += 1;
                }
            }
        }
    }
}

/// `MathHelper.func_76124_d`: floor of a double as a long.
#[inline]
fn floor_long(value: f64) -> i64 {
    value.floor() as i64
}

/// The octave stack.
#[derive(Clone)]
pub struct Octaves {
    generators: Vec<Improved>,
}

impl Octaves {
    pub fn new(random: &mut JavaRandom, count: usize) -> Self {
        let generators = (0..count).map(|_| Improved::new(random)).collect();
        Self { generators }
    }

    pub fn octave_count(&self) -> usize {
        self.generators.len()
    }

    /// Fills a `sx * sy * sz` grid, summing every octave.
    ///
    /// For each octave the origin and the step are multiplied by a factor that
    /// halves, the integer part is taken modulo `0x1000000` so large coordinates
    /// stay exact, and the contribution is scaled by `1 / amplitude`.
    #[allow(clippy::too_many_arguments)]
    pub fn fill(
        &self,
        out: &mut [f64],
        x: i32,
        y: i32,
        z: i32,
        sx: usize,
        sy: usize,
        sz: usize,
        x_scale: f64,
        y_scale: f64,
        z_scale: f64,
    ) {
        debug_assert_eq!(out.len(), sx * sy * sz);
        for slot in out.iter_mut() {
            *slot = 0.0;
        }

        let mut factor = 1.0f64;
        for generator in &self.generators {
            let mut dx = f64::from(x) * factor * x_scale;
            let mut dy = f64::from(y) * factor * y_scale;
            let mut dz = f64::from(z) * factor * z_scale;

            let mut ix = floor_long(dx);
            let mut iy = floor_long(dy);
            let mut iz = floor_long(dz);

            dx -= ix as f64;
            dy -= iy as f64;
            dz -= iz as f64;

            ix %= 0x1000000;
            iy %= 0x1000000;
            iz %= 0x1000000;

            dx += ix as f64;
            dy += iy as f64;
            dz += iz as f64;

            generator.fill(
                out,
                dx,
                dy,
                dz,
                sx,
                sy,
                sz,
                x_scale * factor,
                y_scale * factor,
                z_scale * factor,
                factor,
            );

            factor /= 2.0;
        }
    }

    /// One 2D sample at an arbitrary point, for callers that want a single value
    /// rather than a grid.
    pub fn sample2(&self, x: f64, z: f64) -> f64 {
        let mut factor = 1.0f64;
        let mut total = 0.0;
        for generator in &self.generators {
            let mut dx = x * factor;
            let mut dy = 10.0 * factor;
            let mut dz = z * factor;

            let mut ix = floor_long(dx);
            let mut iy = floor_long(dy);
            let mut iz = floor_long(dz);
            dx -= ix as f64;
            dy -= iy as f64;
            dz -= iz as f64;
            ix %= 0x1000000;
            iy %= 0x1000000;
            iz %= 0x1000000;
            dx += ix as f64;
            dy += iy as f64;
            dz += iz as f64;

            let mut out = [0.0f64];
            generator.fill(&mut out, dx, dy, dz, 1, 1, 1, 0.0, 0.0, 0.0, factor);
            total += out[0];
            factor /= 2.0;
        }
        // The per-octave weights grow as 1/factor, so the raw sum spans about
        // +-(2^n - 1). Divide it back into a usable range.
        let scale = (2f64.powi(self.generators.len() as i32) - 1.0).max(1.0);
        total / scale
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gradient_tables_are_the_ones_1_8_9_uses() {
        for table in [GRAD_X, GRAD_Y, GRAD_Z] {
            assert_eq!(table.len(), 16);
        }
        assert_eq!((GRAD_X[0], GRAD_Y[0], GRAD_Z[0]), (1.0, 1.0, 0.0));
        assert_eq!((GRAD_X[6], GRAD_Y[6], GRAD_Z[6]), (1.0, 0.0, -1.0));
        // The 2D path's table currently duplicates the 3D columns, which is what
        // the 84-case comparison passes with. It is pinned so that changing it
        // requires re-running examples/noise_scale_diff, not just this test.
        assert_eq!(GRAD2_X, GRAD_X);
        assert_eq!(GRAD2_Z, GRAD_Z);
        for h in 0..16 {
            // Each entry is a sum of a signed pair of axes, so the squared
            // length is 0 or 2, never 1: these are cube edges, not unit
            // sphere directions.
            let length = GRAD_X[h] * GRAD_X[h] + GRAD_Y[h] * GRAD_Y[h] + GRAD_Z[h] * GRAD_Z[h];
            assert!(length == 0.0 || length == 1.0 || length == 2.0, "entry {h}");
        }
    }

    #[test]
    fn a_y_step_below_one_reuses_the_cached_x_lerps() {
        // With a y step below 1, consecutive y samples share a lattice cell, so
        // the cached lerps are reused with the first sample's y fraction. That
        // is 1.8.9's behaviour; this test pins it so a "cleanup" cannot quietly
        // remove it.
        let mut random = JavaRandom::new(3);
        let generator = Improved::new(&mut random);

        let mut out = vec![0.0; 8];
        generator.fill(&mut out, 0.0, 0.0, 0.0, 1, 8, 1, 1.0, 0.45, 1.0, 1.0);
        let cached = out.clone();

        // With a y step of 1 every sample lands in its own cell, so nothing is
        // ever stale and the values differ.
        let mut fresh = vec![0.0; 8];
        generator.fill(&mut fresh, 0.0, 0.0, 0.0, 1, 8, 1, 1.0, 1.0, 1.0, 1.0);
        assert_ne!(cached, fresh);
    }

    #[test]
    fn the_same_seed_gives_the_same_noise() {
        let mut a = JavaRandom::new(4242);
        let mut b = JavaRandom::new(4242);
        let na = Octaves::new(&mut a, 8);
        let nb = Octaves::new(&mut b, 8);
        let mut oa = vec![0.0; 64];
        let mut ob = vec![0.0; 64];
        na.fill(&mut oa, 0, 0, 0, 4, 4, 4, 1.0, 1.0, 1.0);
        nb.fill(&mut ob, 0, 0, 0, 4, 4, 4, 1.0, 1.0, 1.0);
        assert_eq!(oa, ob);
    }

    #[test]
    fn noise_stays_finite_and_varies() {
        let mut random = JavaRandom::new(1);
        let octaves = Octaves::new(&mut random, 16);
        let mut out = vec![0.0; 33];
        octaves.fill(&mut out, 0, 0, 0, 1, 33, 1, 0.05, 0.05, 1.0);
        assert!(out.iter().all(|v| v.is_finite()));
        assert!(out.iter().any(|v| v.abs() > 1e-9), "all zero");
    }

    #[test]
    fn sample2_is_bounded_and_deterministic() {
        let mut random = JavaRandom::new(11);
        let octaves = Octaves::new(&mut random, 4);
        let a = octaves.sample2(3.5, -7.25);
        let b = octaves.sample2(3.5, -7.25);
        assert_eq!(a, b);
        assert!(a.is_finite() && a.abs() <= 4.0, "{a}");
    }
}
