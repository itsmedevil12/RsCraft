//! Axis-aligned bounding boxes and the axis-sweep resolvers 1.8 uses.
//!
//! All geometry here is `f64`, exactly as vanilla's `AxisAlignedBB`. The three
//! `calculate_*_offset` methods are called with `self` being a *block* collision
//! box and `other` being the moving entity box, which is the argument order
//! `Entity.moveEntity` uses: `block.calculateXOffset(entityBox, motion)`.
//!
//! The overlap tests are strict (`>`, `<`), so two boxes that merely share a
//! face — resting exactly on top of a block, standing flush against a wall — do
//! not count as overlapping. That strictness is what lets a player stand on a
//! block with `minY` exactly equal to the block's `maxY`.
//!
//! `Aabb::new` normalises corners with [`crate::java::java_min`]/`java_max`
//! (Java's `Math.min`/`Math.max`) and `intersects` is the same strict overlap as
//! Horizon's `Aabb::intersects`; both match 1.8.9 exactly.

use crate::java::{java_max, java_min};

/// An immutable axis-aligned box. Corners are normalised on construction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb {
    pub min_x: f64,
    pub min_y: f64,
    pub min_z: f64,
    pub max_x: f64,
    pub max_y: f64,
    pub max_z: f64,
}

impl Aabb {
    /// Builds a box from two opposite corners, ordering each axis with Java's
    /// `Math.min`/`Math.max` the way `AxisAlignedBB`'s constructor does.
    pub fn new(x1: f64, y1: f64, z1: f64, x2: f64, y2: f64, z2: f64) -> Self {
        Self {
            min_x: java_min(x1, x2),
            min_y: java_min(y1, y2),
            min_z: java_min(z1, z2),
            max_x: java_max(x1, x2),
            max_y: java_max(y1, y2),
            max_z: java_max(z1, z2),
        }
    }

    /// The unit cube occupying block `(x, y, z)` in world space.
    pub fn block(x: i32, y: i32, z: i32) -> Self {
        let (x, y, z) = (f64::from(x), f64::from(y), f64::from(z));
        Self::new(x, y, z, x + 1.0, y + 1.0, z + 1.0)
    }

    /// Shifts the whole box by `(x, y, z)` — vanilla's `offset`.
    pub fn offset(self, x: f64, y: f64, z: f64) -> Self {
        Self {
            min_x: self.min_x + x,
            min_y: self.min_y + y,
            min_z: self.min_z + z,
            max_x: self.max_x + x,
            max_y: self.max_y + y,
            max_z: self.max_z + z,
        }
    }

    /// Sweeps the box along the motion vector — vanilla's `addCoord`.
    ///
    /// Only the tail face in each direction moves, so a positive `x` grows
    /// `max_x` and leaves `min_x` alone. This is the box whose volume is
    /// queried for collisions before any axis is resolved.
    pub fn add_coord(self, x: f64, y: f64, z: f64) -> Self {
        let mut out = self;
        if x < 0.0 {
            out.min_x += x;
        } else {
            out.max_x += x;
        }
        if y < 0.0 {
            out.min_y += y;
        } else {
            out.max_y += y;
        }
        if z < 0.0 {
            out.min_z += z;
        } else {
            out.max_z += z;
        }
        out
    }

    /// Strict three-axis overlap — vanilla's `intersectsWith`.
    pub fn intersects(self, other: &Aabb) -> bool {
        self.max_x > other.min_x
            && self.min_x < other.max_x
            && self.max_y > other.min_y
            && self.min_y < other.max_y
            && self.max_z > other.min_z
            && self.min_z < other.max_z
    }

    /// Clips X motion against `other`, returning the greatest `dx` (magnitude
    /// no larger than the input) that keeps this box from passing through.
    ///
    /// The caller always passes a block box as `self` and the entity box as
    /// `other`; an entity moving in +X is stopped at `other.max_x == self.min_x`.
    pub fn calculate_x_offset(self, other: &Aabb, mut dx: f64) -> f64 {
        if other.max_y > self.min_y
            && other.min_y < self.max_y
            && other.max_z > self.min_z
            && other.min_z < self.max_z
        {
            if dx > 0.0 && other.max_x <= self.min_x {
                let d = self.min_x - other.max_x;
                if d < dx {
                    dx = d;
                }
            } else if dx < 0.0 && other.min_x >= self.max_x {
                let d = self.max_x - other.min_x;
                if d > dx {
                    dx = d;
                }
            }
        }
        dx
    }

    /// Clips Y motion against `other`; a falling entity lands when
    /// `other.min_y` reaches `self.max_y`, a rising one stops at `self.min_y`.
    pub fn calculate_y_offset(self, other: &Aabb, mut dy: f64) -> f64 {
        if other.max_x > self.min_x
            && other.min_x < self.max_x
            && other.max_z > self.min_z
            && other.min_z < self.max_z
        {
            if dy > 0.0 && other.max_y <= self.min_y {
                let d = self.min_y - other.max_y;
                if d < dy {
                    dy = d;
                }
            } else if dy < 0.0 && other.min_y >= self.max_y {
                let d = self.max_y - other.min_y;
                if d > dy {
                    dy = d;
                }
            }
        }
        dy
    }

    /// Clips Z motion against `other`; the mirror of the X resolver.
    pub fn calculate_z_offset(self, other: &Aabb, mut dz: f64) -> f64 {
        if other.max_x > self.min_x
            && other.min_x < self.max_x
            && other.max_y > self.min_y
            && other.min_y < self.max_y
        {
            if dz > 0.0 && other.max_z <= self.min_z {
                let d = self.min_z - other.max_z;
                if d < dz {
                    dz = d;
                }
            } else if dz < 0.0 && other.min_z >= self.max_z {
                let d = self.max_z - other.min_z;
                if d > dz {
                    dz = d;
                }
            }
        }
        dz
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_are_normalised() {
        let a = Aabb::new(1.0, 2.0, 3.0, 0.0, 0.0, 0.0);
        assert_eq!((a.min_x, a.min_y, a.min_z), (0.0, 0.0, 0.0));
        assert_eq!((a.max_x, a.max_y, a.max_z), (1.0, 2.0, 3.0));
    }

    #[test]
    fn touching_faces_do_not_intersect() {
        let floor = Aabb::block(0, 63, 0);
        // Feet exactly on the block top (y = 64.0).
        let player = Aabb::new(-0.3, 64.0, -0.3, 0.3, 65.8, 0.3);
        assert!(!floor.intersects(&player));
    }

    #[test]
    fn falling_lands_exactly_on_the_surface() {
        let floor = Aabb::block(0, 63, 0);
        let player = Aabb::new(-0.3, 64.5, -0.3, 0.3, 66.3, 0.3);
        // Tried to fall 1.0 but the block top is at 64.0, so only -0.5 is allowed.
        let dy = floor.calculate_y_offset(&player, -1.0);
        assert!((dy - -0.5).abs() < 1e-12, "dy = {dy}");
    }

    #[test]
    fn rising_stops_at_the_ceiling() {
        let ceiling = Aabb::block(0, 66, 0); // occupies y 66..67
        let player = Aabb::new(-0.3, 64.0, -0.3, 0.3, 65.8, 0.3);
        let dy = ceiling.calculate_y_offset(&player, 3.0);
        assert!((dy - 0.2).abs() < 1e-12, "dy = {dy}");
    }

    #[test]
    fn horizontal_offset_allows_only_the_gap() {
        let wall = Aabb::block(1, 64, 0); // occupies x 1..2
        let player = Aabb::new(-0.3, 64.0, -0.3, 0.3, 65.8, 0.3);
        let dx = wall.calculate_x_offset(&player, 5.0);
        assert!((dx - 0.7).abs() < 1e-12, "dx = {dx}");
        // Moving away is unlimited because the wall is not in that direction.
        let dx = wall.calculate_x_offset(&player, -5.0);
        assert_eq!(dx, -5.0);
    }
}
