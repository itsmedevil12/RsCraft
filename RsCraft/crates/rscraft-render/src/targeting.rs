//! Block targeting: a ray against the world's shape boxes.
//!
//! 1.8 traces from the eye along the look vector for the block reach distance
//! and reports the first block it hits and which face. This walks block cells in
//! order (Amanatides & Woo) and, inside each non-air cell, does an exact
//! ray/box test against every collision box of the block's shape (so a slab is
//! only hit within its half and a stair reports the step it actually strikes).

use crate::mesh::Face;
use crate::shapes;
use glam::Vec3;
use rscraft_world::world::World;

/// A block struck by a targeting ray.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlockHit {
    /// The block's position.
    pub x: i32,
    pub y: i32,
    pub z: i32,
    /// The face the ray entered through (the face to place against).
    pub face: Face,
    /// Distance from the ray origin to the hit, in blocks.
    pub distance: f64,
}

impl BlockHit {
    /// The block position one step through the hit face — where a placed block
    /// goes.
    pub fn adjacent(&self) -> (i32, i32, i32) {
        let (dx, dy, dz) = self.face.step();
        (self.x + dx, self.y + dy, self.z + dz)
    }
}

/// 1.8 survival reach, in blocks.
pub const REACH_SURVIVAL: f64 = 4.5;
/// 1.8 creative reach, in blocks (used while flying).
pub const REACH_CREATIVE: f64 = 5.0;

/// The first block hit by a ray from `origin` toward `dir`, up to `max_distance`.
///
/// `dir` need not be normalised. `None` means nothing was hit within reach.
pub fn raycast(world: &World, origin: Vec3, dir: Vec3, max_distance: f64) -> Option<BlockHit> {
    let d = dir.as_dvec3();
    let len = d.length();
    if len < 1e-9 {
        return None;
    }
    let d = d / len;
    let o = origin.as_dvec3();

    let mut cell = (o.x.floor() as i32, o.y.floor() as i32, o.z.floor() as i32);
    let o_arr = [o.x, o.y, o.z];
    let d_arr = [d.x, d.y, d.z];

    let step = d_arr.map(|v| {
        if v > 0.0 {
            1
        } else if v < 0.0 {
            -1
        } else {
            0
        }
    });
    let cell_arr = [cell.0, cell.1, cell.2];

    // Distance to the first boundary and the distance between boundaries.
    let mut t_max = [f64::INFINITY; 3];
    let mut t_delta = [f64::INFINITY; 3];
    for i in 0..3 {
        if d_arr[i] != 0.0 {
            let boundary = if d_arr[i] > 0.0 {
                f64::from(cell_arr[i] + 1)
            } else {
                f64::from(cell_arr[i])
            };
            t_max[i] = (boundary - o_arr[i]) / d_arr[i];
            t_delta[i] = (1.0 / d_arr[i]).abs();
        }
    }

    // Bound the walk so a huge `max_distance` cannot spin forever.
    let max_steps = (max_distance.ceil() as i64 * 3 + 9).clamp(1, 4096);
    for _ in 0..max_steps {
        if let Some((face, t)) = hit_cell(world, cell, &o_arr, &d_arr, max_distance) {
            return Some(BlockHit {
                x: cell.0,
                y: cell.1,
                z: cell.2,
                face,
                distance: t,
            });
        }
        // Advance along the axis whose next boundary is nearest.
        let axis = smallest(&t_max);
        if t_max[axis] > max_distance {
            return None;
        }
        match axis {
            0 => cell.0 += step[0],
            1 => cell.1 += step[1],
            _ => cell.2 += step[2],
        }
        t_max[axis] += t_delta[axis];
    }
    None
}

fn smallest(t: &[f64; 3]) -> usize {
    let mut a = 0;
    if t[1] < t[a] {
        a = 1;
    }
    if t[2] < t[a] {
        a = 2;
    }
    a
}

/// Tests the ray against the block at `cell`, returning the nearest entry face
/// and distance, if any, within `max_distance`.
fn hit_cell(
    world: &World,
    cell: (i32, i32, i32),
    o: &[f64; 3],
    d: &[f64; 3],
    max_distance: f64,
) -> Option<(Face, f64)> {
    let block = world.get(cell.0, cell.1, cell.2);
    if block.is_air() {
        return None;
    }
    let (boxes, n) = shapes::world_boxes(block, cell.0, cell.1, cell.2);
    let mut best: Option<(Face, f64)> = None;
    for b in &boxes[..n] {
        if let Some((face, t)) = hit_box(b, o, d)
            && t <= max_distance
            && best.as_ref().is_none_or(|(_, bt)| t < *bt)
        {
            best = Some((face, t));
        }
    }
    best
}

/// Ray vs. one axis-aligned box (`[min_x,min_y,min_z,max_x,max_y,max_z]`). The
/// entry distance and the face it entered through, or `None` for a miss.
fn hit_box(b: &[f64; 6], o: &[f64; 3], d: &[f64; 3]) -> Option<(Face, f64)> {
    let mut tmin = f64::NEG_INFINITY;
    let mut axis = 0usize;
    let mut tmax = f64::INFINITY;
    for i in 0..3 {
        let (lo, hi) = (b[i], b[i + 3]);
        if d[i].abs() < 1e-12 {
            if o[i] < lo || o[i] > hi {
                return None;
            }
        } else {
            let t1 = (lo - o[i]) / d[i];
            let t2 = (hi - o[i]) / d[i];
            let (near, far) = if t1 <= t2 { (t1, t2) } else { (t2, t1) };
            if near > tmin {
                tmin = near;
                axis = i;
            }
            if far < tmax {
                tmax = far;
            }
            if tmin > tmax {
                return None;
            }
        }
    }
    if tmax < 0.0 || tmin < 0.0 {
        return None;
    }
    // Entered through the min face when moving +, the max face when moving -.
    let face = match (axis, d[axis] > 0.0) {
        (0, true) => Face::NegX,
        (0, false) => Face::PosX,
        (1, true) => Face::NegY,
        (1, false) => Face::PosY,
        (_, true) => Face::NegZ,
        (_, false) => Face::PosZ,
    };
    Some((face, tmin))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shapes::{ID_SLAB, ID_STAIRS};
    use rscraft_world::Chunk;

    fn world_with(block: rscraft_world::Block, at: (usize, usize, usize)) -> World {
        let mut world = World::new();
        let mut chunk = Chunk::new(0, 0);
        chunk.set(at.0, at.1, at.2, block);
        world.insert(chunk);
        world
    }

    #[test]
    fn a_ray_hits_the_near_face_of_a_full_block() {
        let world = world_with(rscraft_world::Block::STONE, (2, 0, 0));
        // From (0.5, 0.5, 0.5) toward +X: the block spans x 2..3.
        let hit = raycast(
            &world,
            Vec3::new(0.5, 0.5, 0.5),
            Vec3::new(1.0, 0.0, 0.0),
            5.0,
        )
        .expect("hit");
        assert_eq!((hit.x, hit.y, hit.z), (2, 0, 0));
        assert_eq!(hit.face, Face::NegX);
        assert!(
            (hit.distance - 1.5).abs() < 1e-9,
            "distance {}",
            hit.distance
        );
    }

    #[test]
    fn the_adjacent_cell_is_through_the_hit_face() {
        let world = world_with(rscraft_world::Block::STONE, (2, 0, 0));
        let hit = raycast(
            &world,
            Vec3::new(0.5, 0.5, 0.5),
            Vec3::new(1.0, 0.0, 0.0),
            5.0,
        )
        .unwrap();
        assert_eq!(hit.adjacent(), (1, 0, 0));
    }

    #[test]
    fn reach_stops_the_ray() {
        let world = world_with(rscraft_world::Block::STONE, (10, 0, 0));
        assert!(
            raycast(
                &world,
                Vec3::new(0.5, 0.5, 0.5),
                Vec3::new(1.0, 0.0, 0.0),
                4.5
            )
            .is_none()
        );
    }

    #[test]
    fn a_slab_is_only_hit_within_its_half() {
        // Slab occupies y 0..0.5 at x=2.
        let world = world_with(rscraft_world::Block::new(ID_SLAB, 0), (2, 0, 0));
        // Aim at y = 0.25 (inside the slab) -> hit.
        assert!(
            raycast(
                &world,
                Vec3::new(0.5, 0.25, 0.5),
                Vec3::new(1.0, 0.0, 0.0),
                5.0
            )
            .is_some()
        );
        // Aim at y = 0.75 (above the slab) -> miss.
        assert!(
            raycast(
                &world,
                Vec3::new(0.5, 0.75, 0.5),
                Vec3::new(1.0, 0.0, 0.0),
                5.0
            )
            .is_none()
        );
    }

    #[test]
    fn a_stair_is_hit_on_the_step_side() {
        // Facing +Z: step on the z 0.5..1 half, base on the floor.
        let world = world_with(rscraft_world::Block::new(ID_STAIRS, 0), (2, 0, 0));
        // Aim at the high step (y ~0.75, z in the +Z half) -> hit the step.
        let hit = raycast(
            &world,
            Vec3::new(0.5, 0.75, 0.75),
            Vec3::new(1.0, 0.0, 0.0),
            5.0,
        );
        assert!(hit.is_some(), "should hit the step");
        // Aim just above the base at the low half where there is no step.
        let miss = raycast(
            &world,
            Vec3::new(0.5, 0.75, 0.25),
            Vec3::new(1.0, 0.0, 0.0),
            5.0,
        );
        assert!(miss.is_none(), "no step over the low half");
    }

    #[test]
    fn a_ray_through_empty_space_hits_nothing() {
        let world = world_with(rscraft_world::Block::STONE, (2, 3, 0));
        assert!(
            raycast(
                &world,
                Vec3::new(0.5, 0.5, 0.5),
                Vec3::new(0.0, 0.0, 1.0),
                5.0
            )
            .is_none()
        );
    }
}
