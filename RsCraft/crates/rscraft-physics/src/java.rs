//! Java floating-point helpers, reused from Horizon where they match 1.8.9.
//!
//! The three functions below are adapted from `horizon-core/src/geometry/mod.rs`
//! in the Horizon project:
//!
//! > Copyright (c) 2026 Ludovic Marie and the Horizon contributors
//!
//! and are reproduced here under the MIT License (see `NOTICE.md`). Only the
//! parts whose behaviour is identical in 1.8.9 are taken:
//!
//! * [`java_min`] / [`java_max`] — `java.lang.Math.min/max(double, double)`,
//!   which `AxisAlignedBB`'s constructor uses to normalise its corners. Java's
//!   versions differ from Rust's `f64::min`/`f64::max` on NaN and on signed
//!   zero, so using these keeps corner normalisation bit-faithful.
//! * [`floor_i32`] — `MathHelper.floor_double`, the floor used to turn a
//!   coordinate into a block index.
//!
//! Horizon's collision *resolver* is deliberately **not** reused: its
//! `Axis::step_order` (which reorders to `Y, Z, X` by motion), its
//! `sweep_intersected_blocks` (an ordered ray sweep) and its
//! `VoxelShape::collide` / `COLLISION_EPSILON` clipping are 26.x behaviour. 1.8.9
//! always resolves `Y, X, Z` against the full integer cell range with exact
//! `AxisAlignedBB.calculate*Offset` arithmetic and no epsilon, so that is what
//! this crate implements in [`crate::aabb`].

/// `java.lang.Math.min(double, double)`: NaN wins, and `min(-0.0, 0.0)` is
/// `-0.0`.
pub fn java_min(a: f64, b: f64) -> f64 {
    if a.is_nan() {
        a
    } else if b.is_nan() {
        b
    } else if a == 0.0 && b == 0.0 {
        f64::from_bits(a.to_bits() | b.to_bits())
    } else if a <= b {
        a
    } else {
        b
    }
}

/// `java.lang.Math.max(double, double)`: NaN wins, and `max(-0.0, 0.0)` is
/// `0.0`.
pub fn java_max(a: f64, b: f64) -> f64 {
    if a.is_nan() {
        a
    } else if b.is_nan() {
        b
    } else if a == 0.0 && b == 0.0 {
        f64::from_bits(a.to_bits() & b.to_bits())
    } else if a >= b {
        a
    } else {
        b
    }
}

/// `MathHelper.floor_double`: truncate toward zero, then step down if the
/// result is still above the input. Matches Java's `(int)` cast, including the
/// saturation to the `i32` range and `NaN` → `0`.
pub fn floor_i32(value: f64) -> i32 {
    let truncated = value as i32;
    if value < f64::from(truncated) {
        truncated.saturating_sub(1)
    } else {
        truncated
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn min_max_follow_java_on_zero_and_nan() {
        assert_eq!(java_min(0.0, -0.0).to_bits(), (-0.0f64).to_bits());
        assert_eq!(java_max(0.0, -0.0).to_bits(), 0.0f64.to_bits());
        assert!(java_min(f64::NAN, 1.0).is_nan());
        assert!(java_max(1.0, f64::NAN).is_nan());
        assert_eq!(java_min(3.0, 5.0), 3.0);
        assert_eq!(java_max(3.0, 5.0), 5.0);
    }

    #[test]
    fn floor_i32_matches_math_helper_floor_double() {
        for v in [0.0, -0.0, 0.5, -0.5, 1.0, -1.0, 2.999, -2.999, 16.5, -16.5] {
            assert_eq!(floor_i32(v), v.floor() as i32, "{v}");
        }
    }
}
