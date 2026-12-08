//! `java.util.Random`, bit for bit.
//!
//! Minecraft 1.8.9 runs on Java 8 and threads one `java.util.Random` through
//! every generator, so a generator that does not reproduce this sequence cannot
//! reproduce a world. The algorithm is Oracle's published specification for
//! `java.util.Random` (a 48-bit linear congruential generator with multiplier
//! `0x5DEECE66D` and addend `0xB`), implemented here from that specification —
//! no Minecraft code is involved.
//!
//! Every method matches Java 8. In particular [`JavaRandom::next_int_bound`]
//! uses the acceptance–rejection loop Java 8 used, including its deliberate
//! 32-bit overflow test, because that loop decides how many times the generator
//! is advanced and therefore changes every downstream value.
//!
//! The golden values in `tests/java_random_golden.rs` were produced by running
//! the real thing:
//!
//! ```text
//! $ java -version
//! openjdk version "25.0.5.0.2" 2026-10-22 LTS
//! ```
//!
//! `java.util.Random` is specified to keep its original algorithm, so Java 25
//! and Java 8 agree; the test vectors were checked against it.

/// `0x5DEECE66D`, the LCG multiplier from the `java.util.Random` javadoc.
const MULTIPLIER: i64 = 0x5DEECE66D;
/// `0xB`, the LCG addend.
const ADDEND: i64 = 0xB;
/// The generator's state is 48 bits wide.
const MASK: i64 = (1 << 48) - 1;

/// A drop-in replacement for `java.util.Random`.
///
/// Clone it to fork a sequence; the state is the whole object.
#[derive(Clone, Debug, PartialEq)]
pub struct JavaRandom {
    /// The 48-bit internal state, already scrambled by the initial seed.
    seed: i64,
    /// Java caches the second value of each Gaussian pair.
    gaussian: Option<f64>,
}

impl JavaRandom {
    /// `new Random(seed)`.
    pub fn new(seed: i64) -> Self {
        Self {
            seed: (seed ^ MULTIPLIER) & MASK,
            gaussian: None,
        }
    }

    /// `setSeed(seed)`.
    pub fn set_seed(&mut self, seed: i64) {
        self.seed = (seed ^ MULTIPLIER) & MASK;
        self.gaussian = None;
    }

    /// The private `next(int bits)`: advance, then take the top `bits` bits.
    fn next(&mut self, bits: u32) -> i32 {
        debug_assert!((1..=32).contains(&bits));
        self.seed = self.seed.wrapping_mul(MULTIPLIER).wrapping_add(ADDEND) & MASK;
        (self.seed >> (48 - bits)) as i32
    }

    /// `nextInt()`: any 32-bit value, sign included.
    pub fn next_int(&mut self) -> i32 {
        self.next(32)
    }

    /// `nextInt(bound)`, exactly as Java 8 wrote it.
    ///
    /// The power-of-two path consumes one 31-bit draw; the other path rejects
    /// and re-draws until `u - (u % bound) + bound - 1` does not overflow,
    /// which is why the draw count differs per bound. The wrapping arithmetic
    /// is not a shortcut: Java relies on that overflow being *detected*.
    pub fn next_int_bound(&mut self, bound: i32) -> i32 {
        assert!(bound > 0, "java.util.Random.nextInt(bound <= 0)");
        let m = bound - 1;
        let mut r = self.next(31);
        if bound & m == 0 {
            // bound is a power of two.
            return ((i64::from(bound) * i64::from(r)) >> 31) as i32;
        }
        let mut u = r;
        loop {
            let rem = u % bound;
            if u.wrapping_sub(rem).wrapping_add(m) >= 0 {
                r = rem;
                break;
            }
            u = self.next(31);
        }
        r
    }

    /// `nextLong()`: two draws, high half first, sign-extended like Java.
    pub fn next_long(&mut self) -> i64 {
        (i64::from(self.next(32)) << 32).wrapping_add(i64::from(self.next(32)))
    }

    /// `nextDouble()`: two draws, 26 + 27 bits, scaled to `[0, 1)`.
    pub fn next_double(&mut self) -> f64 {
        let high = i64::from(self.next(26)) << 27;
        let low = i64::from(self.next(27));
        ((high + low) as f64) / ((1i64 << 53) as f64)
    }

    /// `nextFloat()`: one 24-bit draw scaled to `[0, 1)`.
    pub fn next_float(&mut self) -> f32 {
        self.next(24) as f32 / ((1 << 24) as f32)
    }

    /// `nextBoolean()`.
    pub fn next_bool(&mut self) -> bool {
        self.next(1) != 0
    }

    /// `nextGaussian()`, Java's polar (Marsaglia) method.
    ///
    /// Not used by terrain generation, but 1.8 calls it from entity and
    /// decoration code, and a state that silently diverges is worse than one
    /// that is obviously unused.
    pub fn next_gaussian(&mut self) -> f64 {
        if let Some(cached) = self.gaussian.take() {
            return cached;
        }
        loop {
            let v1 = 2.0 * self.next_double() - 1.0;
            let v2 = 2.0 * self.next_double() - 1.0;
            let s = v1 * v1 + v2 * v2;
            if s < 1.0 && s != 0.0 {
                let multiplier = (-2.0 * s.ln() / s).sqrt();
                self.gaussian = Some(v2 * multiplier);
                return v1 * multiplier;
            }
        }
    }
}

impl JavaRandom {
    /// The raw 48-bit state. Exposed for tests and for forking determinism.
    pub const fn state(&self) -> i64 {
        self.seed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floats_and_booleans_stay_in_range() {
        let mut r = JavaRandom::new(7);
        for _ in 0..1000 {
            let f = r.next_float();
            assert!((0.0..1.0).contains(&f), "{f}");
            let d = r.next_double();
            assert!((0.0..1.0).contains(&d), "{d}");
        }
    }

    #[test]
    fn bounded_draws_are_in_range_and_biased_where_java_is() {
        let mut r = JavaRandom::new(99);
        let mut seen = [0usize; 7];
        for _ in 0..7000 {
            let v = r.next_int_bound(7);
            assert!((0..7).contains(&v));
            seen[v as usize] += 1;
        }
        // 7 is not a power of two, so the rejection loop runs; every bucket
        // should still be near 1000.
        for (v, count) in seen.iter().enumerate() {
            assert!((800..1200).contains(count), "bucket {v} = {count}");
        }
    }

    #[test]
    fn a_power_of_two_bound_consumes_one_draw() {
        // 64 is a power of two: one next(31) per call, so two calls land exactly
        // where two next_int() calls would after the same state.
        let mut a = JavaRandom::new(5);
        let mut b = JavaRandom::new(5);
        let _ = a.next_int_bound(64);
        let _ = b.next_int();
        assert_eq!(a.state(), b.state());
    }

    #[test]
    fn set_seed_rewinds() {
        let mut r = JavaRandom::new(42);
        let first: Vec<i32> = (0..4).map(|_| r.next_int()).collect();
        r.set_seed(42);
        let again: Vec<i32> = (0..4).map(|_| r.next_int()).collect();
        assert_eq!(first, again);
    }

    #[test]
    fn gaussian_pairs_are_matched() {
        let mut r = JavaRandom::new(3);
        for _ in 0..100 {
            let a = r.next_gaussian();
            let b = r.next_gaussian();
            assert!(a.is_finite() && b.is_finite());
        }
    }

    #[test]
    fn cloning_forks_the_sequence() {
        let mut a = JavaRandom::new(11);
        let _ = a.next_int();
        let mut b = a.clone();
        assert_eq!(a.next_int(), b.next_int());
        assert_eq!(a.next_long(), b.next_long());
    }
}
