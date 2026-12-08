//! Vanilla's biome-layer random.
//!
//! 1.8's `GenLayer` does not use `java.util.Random`. It carries a 64-bit
//! `chunkSeed` and mixes it with a fixed pair of constants before every draw:
//!
//! ```text
//! chunkSeed = chunkSeed * (chunkSeed * 6364136223846793005 + 1442695040888963407)
//! ```
//!
//! and re-seeds per chunk from the world seed plus the chunk coordinates scaled
//! by `341873128712` and `132897987541`. Those three constants and the mix are
//! documented behaviour of the 1.8 layer stack and are reproduced here; the
//! implementation is written from that description.
//!
//! The point of keeping it separate from [`crate::random::JavaRandom`] is that
//! vanilla keeps it separate: layer draws must not disturb the terrain noise
//! sequence.

/// 64-bit multiplier used by the layer mix.
const LAYER_MULTIPLIER: i64 = 6364136223846793005;
/// Addend used by the layer mix.
const LAYER_ADDEND: i64 = 1442695040888963407;
/// Chunk-translation constant for x, from 1.8's layer seeding.
const X_SCALE: i64 = 341873128712;
/// Chunk-translation constant for z, from 1.8's layer seeding.
const Z_SCALE: i64 = 132897987541;

/// The small deterministic generator behind the biome layers.
#[derive(Clone, Debug)]
pub struct LayerRandom {
    base_seed: i64,
    chunk_seed: i64,
}

impl LayerRandom {
    /// `new(seed)`, before any chunk is chosen.
    pub fn new(seed: i64) -> Self {
        Self {
            base_seed: seed,
            chunk_seed: seed,
        }
    }

    /// The base seed, for tests and for re-deriving a layer.
    pub const fn base_seed(&self) -> i64 {
        self.base_seed
    }

    /// `initChunkSeed(x, z)`: mix in one chunk's coordinates.
    pub fn init_chunk_seed(&mut self, x: i32, z: i32) {
        self.chunk_seed = self.base_seed;
        self.chunk_seed = self.mix(self.chunk_seed);
        self.chunk_seed = self
            .chunk_seed
            .wrapping_add(i64::from(x).wrapping_mul(X_SCALE));
        self.chunk_seed = self
            .chunk_seed
            .wrapping_add(i64::from(z).wrapping_mul(Z_SCALE));
    }

    /// The 64-bit mix used before and after every draw.
    #[inline]
    fn mix(&self, seed: i64) -> i64 {
        seed.wrapping_mul(
            seed.wrapping_mul(LAYER_MULTIPLIER)
                .wrapping_add(LAYER_ADDEND),
        )
    }

    /// `nextInt(bound)`, reading the mixed state's high bits.
    pub fn next_int(&mut self, bound: i32) -> i32 {
        assert!(bound > 0);
        let mut value = ((self.chunk_seed >> 24) % i64::from(bound)) as i32;
        if value < 0 {
            value += bound;
        }
        self.chunk_seed = self.mix(self.chunk_seed);
        self.chunk_seed = self.chunk_seed.wrapping_add(self.base_seed);
        value
    }

    /// A deterministic yes/no at `numerator / denominator` odds.
    pub fn chance(&mut self, numerator: i32, denominator: i32) -> bool {
        self.next_int(denominator) < numerator
    }

    /// `[0, 1)` in steps of `1 / 1024`, from two draw ranges.
    ///
    /// Layer code works in small integer odds; this is the readable version of
    /// the `nextInt(1024) / 1024.0` pattern used to jitter positions.
    pub fn next_fraction(&mut self) -> f32 {
        self.next_int(1024) as f32 / 1024.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_chunk_gives_the_same_draws() {
        let mut a = LayerRandom::new(99);
        let mut b = LayerRandom::new(99);
        a.init_chunk_seed(3, -7);
        b.init_chunk_seed(3, -7);
        for _ in 0..100 {
            assert_eq!(a.next_int(1000), b.next_int(1000));
        }
    }

    #[test]
    fn different_chunks_give_different_draws() {
        let mut a = LayerRandom::new(99);
        let mut b = LayerRandom::new(99);
        a.init_chunk_seed(0, 0);
        b.init_chunk_seed(0, 1);
        let va: Vec<i32> = (0..16).map(|_| a.next_int(1000)).collect();
        let vb: Vec<i32> = (0..16).map(|_| b.next_int(1000)).collect();
        assert_ne!(va, vb);
    }

    #[test]
    fn different_seeds_give_different_draws() {
        let mut a = LayerRandom::new(1);
        let mut b = LayerRandom::new(2);
        a.init_chunk_seed(5, 5);
        b.init_chunk_seed(5, 5);
        let va: Vec<i32> = (0..16).map(|_| a.next_int(1000)).collect();
        let vb: Vec<i32> = (0..16).map(|_| b.next_int(1000)).collect();
        assert_ne!(va, vb);
    }

    #[test]
    fn draws_are_in_range_even_for_negative_states() {
        // `>> 24` keeps the sign, which is why the negative branch exists.
        for seed in [-1, i64::MIN, -123456789012345] {
            let mut r = LayerRandom::new(seed);
            r.init_chunk_seed(-3, 11);
            for _ in 0..500 {
                let v = r.next_int(7);
                assert!((0..7).contains(&v), "seed {seed} gave {v}");
            }
        }
    }

    #[test]
    fn fractions_stay_in_the_unit_interval() {
        let mut r = LayerRandom::new(4);
        r.init_chunk_seed(1, 1);
        for _ in 0..1000 {
            let f = r.next_fraction();
            assert!((0.0..1.0).contains(&f));
        }
    }

    #[test]
    fn chance_is_roughly_the_asked_odds() {
        let mut r = LayerRandom::new(17);
        let mut hits = 0;
        for i in 0..10_000 {
            r.init_chunk_seed(i, 0);
            if r.chance(1, 4) {
                hits += 1;
            }
        }
        assert!((2200..2800).contains(&hits), "{hits} of 10000");
    }

    #[test]
    fn the_base_seed_is_not_changed_by_chunk_seeding() {
        let mut r = LayerRandom::new(1234);
        r.init_chunk_seed(9, 9);
        let _ = r.next_int(100);
        assert_eq!(r.base_seed(), 1234);
    }
}
