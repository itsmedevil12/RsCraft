//! A small ground pathfinder over block positions.
//!
//! 1.8's `PathNavigateGround` uses `WalkNodeProcessor` with 1-block steps,
//! falls up to 3, diagonal moves and a 16-block search radius. This keeps the
//! same moves and limits with a plain A*; it does not model doors, fences or
//! water, which are [`crate::Certainty::Uncertain`] for now.

use crate::mob::EntityWorld;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

/// Finds short ground paths.
pub struct PathFinder<'w> {
    pub world: &'w dyn EntityWorld,
    pub max_nodes: usize,
}

impl<'w> PathFinder<'w> {
    pub fn new(world: &'w dyn EntityWorld) -> Self {
        Self {
            world,
            max_nodes: 512,
        }
    }

    fn walkable(&self, x: i32, y: i32, z: i32) -> bool {
        self.world.is_air(x, y, z)
            && self.world.is_air(x, y + 1, z)
            && self.world.collision_box(x, y - 1, z).is_some()
    }

    fn height_at(&self, x: i32, z: i32, near: i32) -> Option<i32> {
        for y in (near - 3)..=(near + 1) {
            if self.walkable(x, y, z) {
                return Some(y);
            }
        }
        None
    }

    /// A path of block centres from `start` to `goal`, excluding the start.
    pub fn find(&self, start: [i32; 3], goal: [i32; 3]) -> Option<Vec<[f64; 3]>> {
        let start_y = self.height_at(start[0], start[2], start[1])?;
        let goal_y = self.height_at(goal[0], goal[2], goal[1])?;
        let start = (start[0], start_y, start[2]);
        let goal = (goal[0], goal_y, goal[2]);
        let mut open = BinaryHeap::new();
        let mut came: HashMap<(i32, i32, i32), (i32, i32, i32)> = HashMap::new();
        let mut cost: HashMap<(i32, i32, i32), u32> = HashMap::new();
        open.push(Reverse((0u32, start)));
        cost.insert(start, 0);
        let mut visited = 0;
        while let Some(Reverse((_, current))) = open.pop() {
            if current == goal {
                let mut path = Vec::new();
                let mut at = goal;
                while at != start {
                    path.push([
                        f64::from(at.0) + 0.5,
                        f64::from(at.1),
                        f64::from(at.2) + 0.5,
                    ]);
                    at = *came.get(&at)?;
                }
                path.reverse();
                return Some(path);
            }
            visited += 1;
            if visited > self.max_nodes {
                return None;
            }
            let base = *cost.get(&current)?;
            for (dx, dz) in [
                (1, 0),
                (-1, 0),
                (0, 1),
                (0, -1),
                (1, 1),
                (1, -1),
                (-1, 1),
                (-1, -1),
            ] {
                let (nx, nz) = (current.0 + dx, current.2 + dz);
                let Some(ny) = self.height_at(nx, nz, current.1) else {
                    continue;
                };
                if (ny - current.1).abs() > 1 {
                    continue;
                }
                let step = if dx != 0 && dz != 0 { 14 } else { 10 };
                let next_cost = base + step + if ny > current.1 { 4 } else { 0 };
                let key = (nx, ny, nz);
                if next_cost < *cost.get(&key).unwrap_or(&u32::MAX) {
                    cost.insert(key, next_cost);
                    came.insert(key, current);
                    let dx2 = (goal.0 - nx).abs() as u32;
                    let dz2 = (goal.2 - nz).abs() as u32;
                    let dy2 = (goal.1 - ny).unsigned_abs();
                    open.push(Reverse((next_cost + 10 * (dx2 + dz2 + dy2), key)));
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mob::tests::TestWorld;

    #[test]
    fn a_flat_world_gets_a_straight_path() {
        let world = TestWorld::flat(64);
        let finder = PathFinder::new(&world);
        let path = finder.find([0, 64, 0], [5, 64, 0]).expect("path");
        assert!(!path.is_empty());
        assert_eq!(path.last().unwrap()[0], 5.5);
    }

    #[test]
    fn a_wall_is_walked_around() {
        struct Wall;
        impl EntityWorld for Wall {
            fn collision_box(&self, x: i32, y: i32, z: i32) -> Option<rscraft_physics::aabb::Aabb> {
                (y < 64 || (x == 3 && z == 0 && y < 66))
                    .then(|| rscraft_physics::aabb::Aabb::block(x, y, z))
            }
            fn is_air(&self, x: i32, y: i32, z: i32) -> bool {
                y >= 64 && !(x == 3 && z == 0 && y < 66)
            }
            fn light(&self, _x: i32, _y: i32, _z: i32) -> u8 {
                15
            }
            fn biome(&self, _x: i32, _z: i32) -> u8 {
                1
            }
        }
        let finder = PathFinder::new(&Wall);
        let path = finder.find([0, 64, 0], [6, 64, 0]).expect("path");
        assert!(path.iter().any(|p| p[2] != 0.5), "path did not leave z=0");
    }
}
