//! Pins the first value where this crate still diverges from vanilla.
//!
//! The depth-noise call the density field makes is `func_76305_a(x, z, 5, 5, 200,
//! 200, 0.5)`, which forwards to `func_76304_a(x, 10, z, 5, 1, 5, 200, 1.0, 200)`.
//! That is the `sy == 1` shape, and it is the only shape in the whole generator
//! whose octave arithmetic this crate does not reproduce.
//!
//! Vanilla's value for the first cell, from `probe/NoiseScale.java`:
//!
//! ```text
//! YSY1_10 head -0.09308558182719824 mid -0.25975489001534496
//! ```
//!
//! and the same numbers for y = 0, 10 and 40, which is how we know the path
//! genuinely ignores y rather than computing it and rounding it away.
//!
//! The test is ignored because it documents a known gap rather than passing: the
//! crate currently produces 0.5864080071499254 here. Both the dedicated `sy == 1`
//! branch and the general 3D path get it wrong differently (0.5864 and 0.2094), so
//! the fix is a proper transcription of vanilla's `func_76308_a` `sy == 1` block,
//! not a matter of choosing one path over the other.

use rscraft_worldgen::noise::Octaves;
use rscraft_worldgen::random::JavaRandom;

#[test]
#[ignore = "sy == 1 octave path does not match vanilla yet; pins the target value"]
fn depth_noise_first_cell_matches_vanilla() {
    let mut random = JavaRandom::new(12345);
    let stack = Octaves::new(&mut random, 1);
    let mut out = vec![0.0f64; 25];
    stack.fill(&mut out, 0, 10, 0, 5, 1, 5, 200.0, 1.0, 200.0);
    assert_eq!(out[0], -0.09308558182719824);
    assert_eq!(out[12], -0.25975489001534496);
}

/// The `sy == 1` path must not depend on y, which is what vanilla does.
#[test]
fn depth_noise_ignores_y() {
    let mut random = JavaRandom::new(12345);
    let a = Octaves::new(&mut random, 1);
    let mut first = vec![0.0f64; 25];
    a.fill(&mut first, 0, 0, 0, 5, 1, 5, 200.0, 1.0, 200.0);

    let mut random = JavaRandom::new(12345);
    let b = Octaves::new(&mut random, 1);
    let mut second = vec![0.0f64; 25];
    b.fill(&mut second, 0, 40, 0, 5, 1, 5, 200.0, 1.0, 200.0);

    assert_eq!(first, second, "vanilla returns the same values for any y");
}
