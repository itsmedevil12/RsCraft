//! Flat colours standing in for Mojang's textures.
//!
//! Nothing here is taken from the game: each block gets one solid colour per
//! face, and a face is shaded so the geometry reads without any lighting pass.
//! `grass` is the one block that is not one colour — its top is green and its
//! sides are dirt, which is what 1.8's grass block looks like from outside.

use crate::mesh::Face;
use crate::shapes::{ID_SLAB, ID_STAIRS};
use rscraft_world::Block;
use rscraft_world::block::{ID_BEDROCK, ID_DIRT, ID_GRASS, ID_STONE};

/// How much light each face receives. A stand-in for 1.8's fixed per-face
/// shading in `BlockModelRenderer`.
pub(crate) fn face_shade(face: Face) -> f32 {
    match face {
        Face::PosY => 1.00,
        Face::NegY => 0.50,
        Face::NegZ => 0.80,
        Face::PosZ => 0.80,
        Face::NegX => 0.60,
        Face::PosX => 0.60,
    }
}

/// The base colour of a block's face, before shading.
fn base_color(block: Block, face: Face) -> [u8; 3] {
    match block.id() {
        ID_BEDROCK => [0x37, 0x37, 0x37],
        ID_STONE => [0x7f, 0x7f, 0x7f],
        ID_DIRT => [0x86, 0x60, 0x43],
        ID_GRASS => match face {
            Face::PosY => [0x5f, 0x9e, 0x35],
            Face::NegY => [0x86, 0x60, 0x43],
            _ => [0x79, 0x58, 0x3f],
        },
        // Stone slab reads as smooth stone; oak stairs as planks.
        ID_SLAB => [0x8a, 0x8a, 0x8a],
        ID_STAIRS => [0x9c, 0x7d, 0x4e],
        _ => [0xff, 0x00, 0xff],
    }
}

/// The vertex colour of `block`'s `face`: base colour times the face shade, as
/// RGBA8. The alpha byte is opaque today and is kept for ambient occlusion.
pub fn face_color(block: Block, face: Face) -> [u8; 4] {
    let shade = face_shade(face);
    let base = base_color(block, face);
    let scale = |c: u8| (f32::from(c) * shade).round().clamp(0.0, 255.0) as u8;
    [scale(base[0]), scale(base[1]), scale(base[2]), 255]
}

/// The clear colour: a flat sky blue, so a hole in the terrain is obvious.
pub const SKY: [f64; 3] = [0.45, 0.62, 0.86];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_top_face_is_the_brightest() {
        for block in [Block::STONE, Block::DIRT, Block::BEDROCK] {
            let top = face_color(block, Face::PosY)[0];
            let side = face_color(block, Face::NegX)[0];
            let bottom = face_color(block, Face::NegY)[0];
            assert!(
                top > side && side > bottom,
                "{block:?}: {top} {side} {bottom}"
            );
        }
    }

    #[test]
    fn grass_is_green_on_top_and_brown_on_the_side() {
        let top = face_color(Block::GRASS, Face::PosY);
        let side = face_color(Block::GRASS, Face::NegX);
        assert!(
            top[1] > top[0] && top[1] > top[2],
            "top must be green: {top:?}"
        );
        assert!(
            side[0] > side[1] && side[1] > side[2],
            "side must be brown: {side:?}"
        );
    }

    #[test]
    fn every_colour_is_opaque() {
        for block in [Block::BEDROCK, Block::STONE, Block::DIRT, Block::GRASS] {
            for face in Face::ALL {
                assert_eq!(face_color(block, face)[3], 255);
            }
        }
    }
}
