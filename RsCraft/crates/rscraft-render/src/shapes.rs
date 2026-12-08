//! Block shapes beyond the full cube: slabs and stairs.
//!
//! A block is described by up to two local boxes in the unit cube `0..1`. A full
//! block is one `[0,0,0 .. 1,1,1]` box; a slab is one half-height box; a stair is
//! a base slab plus an upper step on the half of the footprint its facing points
//! toward. The same boxes drive collision (through the physics `World` adapter),
//! meshing and ray targeting, so they cannot drift apart.
//!
//! The block ids and metadata follow 1.8: slab `44` (metadata bit 8 = upper
//! half) and oak stairs `53` (metadata `& 3` = facing, bit 4 = upside-down). The
//! three stair "shape" bits (inner/outer corners) are ignored — every stair is
//! straight, which is all the step-up test needs.

use rscraft_world::Block;

/// 1.8 `Block.stone_slab` / `Block.stone_slab2`.
pub const ID_SLAB: u16 = 44;
/// 1.8 `Block.oak_stairs`.
pub const ID_STAIRS: u16 = 53;

/// One local box: `[min_x, min_y, min_z, max_x, max_y, max_z]`, all in `0..=1`.
pub type LocalBox = [f32; 6];

/// The shape a block renders and collides as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockShape {
    /// A full one-block cube.
    Full,
    /// A half-height slab; `top` is the upper half.
    Slab { top: bool },
    /// A straight stair; `facing` is 0=+Z, 1=−X, 2=−Z, 3=+X (1.8 horizontal
    /// index), and `top` is an upside-down ("flipped") stair.
    Stairs { facing: u8, top: bool },
}

impl BlockShape {
    /// The local boxes for this shape (up to two) and how many are used.
    pub fn boxes(self) -> ([LocalBox; 2], usize) {
        let zero: LocalBox = [0.0; 6];
        match self {
            BlockShape::Full => ([[0.0, 0.0, 0.0, 1.0, 1.0, 1.0], zero], 1),
            BlockShape::Slab { top } => {
                let y = if top { [0.5, 1.0] } else { [0.0, 0.5] };
                ([[0.0, y[0], 0.0, 1.0, y[1], 1.0], zero], 1)
            }
            BlockShape::Stairs { facing, top } => {
                let base: LocalBox = [0.0, 0.0, 0.0, 1.0, 0.5, 1.0];
                let step: LocalBox = match facing {
                    0 => [0.0, 0.5, 0.5, 1.0, 1.0, 1.0], // +Z half
                    1 => [0.0, 0.5, 0.0, 0.5, 1.0, 1.0], // -X half
                    2 => [0.0, 0.5, 0.0, 1.0, 1.0, 0.5], // -Z half
                    _ => [0.5, 0.5, 0.0, 1.0, 1.0, 1.0], // +X half
                };
                if top {
                    ([flip_y(base), flip_y(step)], 2)
                } else {
                    ([base, step], 2)
                }
            }
        }
    }

    /// The tight bounding box of the shape in local coordinates.
    pub fn bounds(self) -> LocalBox {
        match self {
            BlockShape::Full => [0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            BlockShape::Slab { top } => {
                let y = if top { [0.5, 1.0] } else { [0.0, 0.5] };
                [0.0, y[0], 0.0, 1.0, y[1], 1.0]
            }
            // A straight stair always spans the full cube.
            BlockShape::Stairs { .. } => [0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        }
    }
}

/// Mirror a box vertically within the unit cube (upside-down stairs).
fn flip_y(b: LocalBox) -> LocalBox {
    // indices: 0=min_x 1=min_y 2=min_z 3=max_x 4=max_y 5=max_z
    [b[0], 1.0 - b[4], b[2], b[3], 1.0 - b[1], b[5]]
}

/// The shape of `block`. Anything that is not a slab or stair is a full cube.
pub fn shape_of(block: Block) -> BlockShape {
    match block.id() {
        ID_SLAB => BlockShape::Slab {
            top: block.meta() & 8 != 0,
        },
        ID_STAIRS => BlockShape::Stairs {
            facing: block.meta() & 3,
            top: block.meta() & 4 != 0,
        },
        _ => BlockShape::Full,
    }
}

/// Whether the block is a partial shape (not a full cube).
pub fn is_partial(block: Block) -> bool {
    !matches!(shape_of(block), BlockShape::Full)
}

/// Whether the block fully hides a face of the block it touches: a solid full
/// cube. Air and partial shapes do not.
pub fn occludes_full_face(block: Block) -> bool {
    !block.is_air() && !is_partial(block)
}

/// The block's local boxes (up to two) and how many are used.
pub fn block_boxes(block: Block) -> ([LocalBox; 2], usize) {
    shape_of(block).boxes()
}

/// The block's boxes in world coordinates, as `f64` min/max corners.
pub fn world_boxes(block: Block, x: i32, y: i32, z: i32) -> ([[f64; 6]; 2], usize) {
    let (boxes, n) = block_boxes(block);
    let (bx, by, bz) = (f64::from(x), f64::from(y), f64::from(z));
    let map = |b: LocalBox| {
        [
            bx + f64::from(b[0]),
            by + f64::from(b[1]),
            bz + f64::from(b[2]),
            bx + f64::from(b[3]),
            by + f64::from(b[4]),
            bz + f64::from(b[5]),
        ]
    };
    ([map(boxes[0]), map(boxes[1])], n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slab(meta: u8) -> Block {
        Block::new(ID_SLAB, meta)
    }

    fn stairs(meta: u8) -> Block {
        Block::new(ID_STAIRS, meta)
    }

    #[test]
    fn a_slab_is_one_half_height_box() {
        let (boxes, n) = block_boxes(slab(0));
        assert_eq!(n, 1);
        assert_eq!(boxes[0], [0.0, 0.0, 0.0, 1.0, 0.5, 1.0]);
        let (boxes, n) = block_boxes(slab(8));
        assert_eq!(n, 1);
        assert_eq!(boxes[0], [0.0, 0.5, 0.0, 1.0, 1.0, 1.0]);
    }

    #[test]
    fn a_stair_is_a_base_slab_plus_a_step_on_the_facing_side() {
        let (boxes, n) = block_boxes(stairs(0)); // facing +Z
        assert_eq!(n, 2);
        assert_eq!(boxes[0], [0.0, 0.0, 0.0, 1.0, 0.5, 1.0]);
        assert_eq!(boxes[1], [0.0, 0.5, 0.5, 1.0, 1.0, 1.0]);

        let (boxes, _) = block_boxes(stairs(3)); // facing +X
        assert_eq!(boxes[1], [0.5, 0.5, 0.0, 1.0, 1.0, 1.0]);
    }

    #[test]
    fn upside_down_stairs_are_flipped() {
        let (boxes, _) = block_boxes(stairs(4));
        // Base moved to the top half, step to the bottom +Z half.
        assert_eq!(boxes[0], [0.0, 0.5, 0.0, 1.0, 1.0, 1.0]);
        assert_eq!(boxes[1], [0.0, 0.0, 0.5, 1.0, 0.5, 1.0]);
    }

    #[test]
    fn only_full_cubes_occlude_a_face() {
        assert!(occludes_full_face(Block::STONE));
        assert!(!occludes_full_face(Block::AIR));
        assert!(!occludes_full_face(slab(0)));
        assert!(!occludes_full_face(stairs(0)));
    }

    #[test]
    fn world_boxes_are_offset_by_the_block_position() {
        let (boxes, n) = world_boxes(slab(0), 3, 5, -2);
        assert_eq!(n, 1);
        assert_eq!(boxes[0], [3.0, 5.0, -2.0, 4.0, 5.5, -1.0]);
    }

    #[test]
    fn a_full_block_is_one_unit_cube() {
        let (boxes, n) = block_boxes(Block::STONE);
        assert_eq!(n, 1);
        assert_eq!(boxes[0], [0.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
        assert!(!is_partial(Block::STONE));
        assert!(is_partial(slab(0)) && is_partial(stairs(0)));
    }
}
