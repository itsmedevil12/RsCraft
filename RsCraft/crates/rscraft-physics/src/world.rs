//! The minimal world the physics needs: block collision shapes and slipperiness.
//!
//! Nothing here loads a level or knows about chunks. A caller supplies any type
//! implementing [`World`]; the crate only ever asks it two questions — "what are
//! this block's collision boxes?" and "how slippery is it?" — which is all 1.8's
//! `Entity.moveEntity` and `moveEntityWithHeading` need.

use crate::aabb::Aabb;
use crate::java::floor_i32;
use crate::math::DEFAULT_SLIPPERINESS;

/// Read-only view of the blocks around the player.
pub trait World {
    /// The block's first collision box in world coordinates, or `None` for air
    /// and any block with no collision shape. Vanilla's
    /// `getCollisionBoundingBox`.
    fn collision_box(&self, x: i32, y: i32, z: i32) -> Option<Aabb>;

    /// Every collision box of one block. Full blocks return one; stairs return
    /// two (a base slab plus an upper step), which is why this is plural. The
    /// default wraps [`World::collision_box`].
    fn collision_boxes(&self, x: i32, y: i32, z: i32) -> Vec<Aabb> {
        match self.collision_box(x, y, z) {
            Some(b) => vec![b],
            None => Vec::new(),
        }
    }

    /// The block's `slipperiness`. Only consulted for the block directly under
    /// the player's feet. Defaults to the ordinary `0.6`.
    fn slipperiness(&self, _x: i32, _y: i32, _z: i32) -> f32 {
        DEFAULT_SLIPPERINESS
    }

    /// Every block collision box that falls in the integer cell range the sweep
    /// box spans — vanilla's `getCollidingBoundingBoxes`.
    ///
    /// The range is `floor(min) .. floor(max + 1)` on each axis, matching the
    /// `+ 1.0` vanilla adds so a box that ends exactly on an integer boundary
    /// still gathers the block in front of it (harmless: the strict offset
    /// resolvers ignore a block the box only touches).
    fn get_colliders(&self, sweep: &Aabb) -> Vec<Aabb> {
        let mut out = Vec::new();
        let x0 = floor_i32(sweep.min_x);
        let x1 = floor_i32(sweep.max_x + 1.0);
        let y0 = floor_i32(sweep.min_y);
        let y1 = floor_i32(sweep.max_y + 1.0);
        let z0 = floor_i32(sweep.min_z);
        let z1 = floor_i32(sweep.max_z + 1.0);
        for x in x0..x1 {
            for y in y0..y1 {
                for z in z0..z1 {
                    out.extend(self.collision_boxes(x, y, z));
                }
            }
        }
        out
    }

    /// Whether anything in the world overlaps `sweep`'s cell range.
    ///
    /// This is the `!!getCollidingBoundingBoxes(...).isEmpty()` test the
    /// sneaking edge clamp performs; like vanilla it only checks the gathered
    /// range, not a true intersection.
    fn cell_range_occupied(&self, sweep: &Aabb) -> bool {
        let x0 = floor_i32(sweep.min_x);
        let x1 = floor_i32(sweep.max_x + 1.0);
        let y0 = floor_i32(sweep.min_y);
        let y1 = floor_i32(sweep.max_y + 1.0);
        let z0 = floor_i32(sweep.min_z);
        let z1 = floor_i32(sweep.max_z + 1.0);
        for x in x0..x1 {
            for y in y0..y1 {
                for z in z0..z1 {
                    if !self.collision_boxes(x, y, z).is_empty() {
                        return true;
                    }
                }
            }
        }
        false
    }
}
