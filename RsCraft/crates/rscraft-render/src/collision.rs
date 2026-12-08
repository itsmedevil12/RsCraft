//! Bridges `rscraft-world`'s block grid to `rscraft-physics`'s [`World`] seam.
//!
//! The physics crate knows nothing about blocks; it asks for a block's collision
//! boxes and its slipperiness at integer coordinates. This adapter answers from
//! a [`rscraft_world::World`], turning a `u16` block (`id << 4 | meta`) into a
//! shape via [`crate::shapes`] — a full cube, a slab or a stair.

use crate::shapes;
use rscraft_physics::World as PhysicsWorld;
use rscraft_physics::aabb::Aabb;
use rscraft_world::Block;
use rscraft_world::world::World;

/// Every collision box of `block` at block coordinates `(x, y, z)` in world
/// space. Air has none; a slab one; a stair two.
pub fn block_collision_boxes(block: Block, x: i32, y: i32, z: i32) -> Vec<Aabb> {
    if block.is_air() {
        return Vec::new();
    }
    let (boxes, n) = shapes::world_boxes(block, x, y, z);
    (0..n)
        .map(|i| {
            let b = boxes[i];
            Aabb::new(b[0], b[1], b[2], b[3], b[4], b[5])
        })
        .collect()
}

/// The first collision box of a block, or `None` for air. Kept for callers that
/// only care that a block collides (targeting uses the full list).
pub fn block_collision_box(block: Block, x: i32, y: i32, z: i32) -> Option<Aabb> {
    block_collision_boxes(block, x, y, z).into_iter().next()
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

    fn collision_boxes(&self, x: i32, y: i32, z: i32) -> Vec<Aabb> {
        block_collision_boxes(self.world.get(x, y, z), x, y, z)
    }

    // `slipperiness` keeps the trait default of 0.6: nothing here is ice.
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shapes::{ID_SLAB, ID_STAIRS};
    use rscraft_physics::{Input, Player};
    use rscraft_world::flat::flat_world;
    use rscraft_world::world::ChunkPos;

    #[test]
    fn air_has_no_box_and_solids_are_full_cubes() {
        assert!(block_collision_boxes(Block::AIR, 2, 3, 4).is_empty());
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
    fn a_slab_has_one_half_box_and_stairs_have_two() {
        let slab = block_collision_boxes(Block::new(ID_SLAB, 0), 0, 0, 0);
        assert_eq!(slab.len(), 1);
        assert!((slab[0].max_y - 0.5).abs() < 1e-6);

        let stair = block_collision_boxes(Block::new(ID_STAIRS, 0), 0, 0, 0);
        assert_eq!(stair.len(), 2);
        assert!((stair[0].max_y - 0.5).abs() < 1e-6, "base slab");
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
    fn a_player_steps_up_a_slab_in_the_world() {
        // Flat ground (grass top y = 6) with a half-slab field starting at x = 2.
        let mut world = flat_world(0);
        let slab = Block::new(ID_SLAB, 0);
        {
            let chunk = world.chunk_mut(ChunkPos::new(0, 0)).unwrap();
            for x in 2..12 {
                for z in 0..12 {
                    chunk.set(x, 6, z, slab);
                }
            }
        }
        let ctx = WorldCollision::new(&world);
        let mut p = Player::new(0.5, 6.0, 0.5);
        p.yaw = -90.0; // toward +X
        let walk = Input {
            forward: 1.0,
            ..Input::default()
        };
        for _ in 0..40 {
            p.tick(&ctx, walk);
        }
        assert!(p.on_ground);
        assert!(
            (p.pos.y - 6.5).abs() < 1e-6,
            "stepped onto the slab: {}",
            p.pos.y
        );
    }

    #[test]
    fn a_player_climbs_a_stair_in_the_world() {
        // Stairs facing +X (meta 3) starting at x = 2; walking +X must climb the
        // 0.5 base and then the 0.5 step, so the feet reach y = 7.0.
        let mut world = flat_world(0);
        let stair = Block::new(ID_STAIRS, 3);
        {
            let chunk = world.chunk_mut(ChunkPos::new(0, 0)).unwrap();
            for x in 2..12 {
                for z in 0..12 {
                    chunk.set(x, 6, z, stair);
                }
            }
        }
        let ctx = WorldCollision::new(&world);
        let mut p = Player::new(0.5, 6.0, 0.5);
        p.yaw = -90.0;
        let walk = Input {
            forward: 1.0,
            ..Input::default()
        };
        let mut max_y: f64 = p.pos.y;
        for _ in 0..60 {
            p.tick(&ctx, walk);
            max_y = max_y.max(p.pos.y);
        }
        assert!(max_y > 6.9, "climbed the stair to {max_y}");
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
