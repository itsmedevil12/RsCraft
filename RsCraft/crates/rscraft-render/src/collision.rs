//! Bridges `rscraft-world`'s block grid to `rscraft-physics`'s [`World`] seam.
//!
//! The physics crate knows nothing about blocks; it asks only for a collision
//! box and a slipperiness at integer coordinates. This adapter answers from a
//! [`rscraft_world::World`], turning a `u16` block (`id << 4 | meta`) into a
//! shape.
//!
//! Every block this milestone defines (bedrock, stone, dirt, grass) is a full
//! opaque cube, so a non-air id is a unit box and the metadata is irrelevant.
//! [`block_collision_box`] still takes the whole [`Block`] so that a future
//! shape table (slabs, stairs, fences) can branch on `id`/`meta` without moving
//! the call site.

use rscraft_physics::World as PhysicsWorld;
use rscraft_physics::aabb::Aabb;
use rscraft_world::Block;
use rscraft_world::world::World;

/// The collision box of `block` at block coordinates `(x, y, z)`, in world
/// space, or `None` for air. `meta` is unused today (all shapes are full cubes).
pub fn block_collision_box(block: Block, x: i32, y: i32, z: i32) -> Option<Aabb> {
    if block.is_air() {
        None
    } else {
        // Full cube. Meta would select a partial box for slabs/stairs later.
        Some(Aabb::block(x, y, z))
    }
}

/// A borrowing view of a [`World`] as a [`PhysicsWorld`].
pub struct WorldCollision<'w> {
    world: &'w World,
}

impl<'w> WorldCollision<'w> {
    pub fn new(world: &'w World) -> Self {
        Self { world }
    }
}

impl PhysicsWorld for WorldCollision<'_> {
    fn collision_box(&self, x: i32, y: i32, z: i32) -> Option<Aabb> {
        block_collision_box(self.world.get(x, y, z), x, y, z)
    }

    // `slipperiness` keeps the trait default of 0.6: nothing in this milestone
    // is ice.
}

#[cfg(test)]
mod tests {
    use super::*;
    use rscraft_physics::{Input, Player};
    use rscraft_world::flat::flat_world;

    #[test]
    fn air_has_no_box_and_solids_are_full_cubes() {
        assert_eq!(block_collision_box(Block::AIR, 2, 3, 4), None);
        let b = block_collision_box(Block::STONE, 2, 3, 4).expect("stone collides");
        assert_eq!((b.min_x, b.min_y, b.min_z), (2.0, 3.0, 4.0));
        assert_eq!((b.max_x, b.max_y, b.max_z), (3.0, 4.0, 5.0));
        // Meta does not change a full cube.
        assert_eq!(
            block_collision_box(Block::new(Block::STONE.id(), 7), 0, 0, 0),
            Some(Aabb::block(0, 0, 0))
        );
    }

    #[test]
    fn a_player_lands_on_the_flat_world_surface() {
        // The flat world's grass occupies y = 5, so its top is y = 6.
        let world = flat_world(0);
        let ctx = WorldCollision::new(&world);
        let mut p = Player::new(0.5, 10.0, 0.5);
        for _ in 0..40 {
            p.tick(&ctx, Input::default());
        }
        assert!(p.on_ground, "should land on the surface");
        assert!((p.pos.y - 6.0).abs() < 1e-6, "feet at {}", p.pos.y);
    }

    #[test]
    fn walking_moves_the_player_across_the_flat_world() {
        let world = flat_world(1);
        let ctx = WorldCollision::new(&world);
        let mut p = Player::new(0.5, 6.0, 0.5);
        p.yaw = -90.0; // toward +X
        let start = p.pos.x;
        let walk = Input {
            forward: 1.0,
            ..Input::default()
        };
        for _ in 0..40 {
            p.tick(&ctx, walk);
        }
        assert!(p.pos.x > start + 1.0, "walked to {}", p.pos.x);
        assert!((p.pos.y - 6.0).abs() < 1e-6, "stayed on the surface");
    }
}
