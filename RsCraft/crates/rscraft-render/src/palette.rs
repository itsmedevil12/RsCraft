//! Flat colours standing in for Mojang's textures.
//!
//! Nothing here is taken from the game: each block gets one solid colour per
//! face, and a face is shaded so the geometry reads without any lighting pass.
//! `grass` is the one block that is not one colour — its top is green and its
//! sides are dirt, which is what 1.8's grass block looks like from outside.

use crate::mesh::Face;
use crate::shapes::{ID_SLAB, ID_STAIRS};
use rscraft_items::{ItemId, ItemStack, block_state};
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
    let meta = block.meta();
    match block.id() {
        ID_BEDROCK => [0x37, 0x37, 0x37],
        ID_STONE => match meta {
            1 => [0x9a, 0x6b, 0x5c], // granite
            2 => [0x9f, 0x7b, 0x6d], // polished granite
            3 => [0xc8, 0xc8, 0xc4], // diorite
            4 => [0xd0, 0xd0, 0xcc], // polished diorite
            5 => [0x8a, 0x8a, 0x88], // andesite
            6 => [0x96, 0x96, 0x94], // polished andesite
            _ => [0x7f, 0x7f, 0x7f],
        },
        ID_DIRT => [0x86, 0x60, 0x43],
        ID_GRASS => match face {
            Face::PosY => [0x5f, 0x9e, 0x35],
            Face::NegY => [0x86, 0x60, 0x43],
            _ => [0x79, 0x58, 0x3f],
        },
        5 => match meta {
            1 => [0xb0, 0x8b, 0x54], // spruce
            2 => [0xc8, 0xba, 0x86], // birch
            3 => [0xa8, 0x7a, 0x4e], // jungle
            4 => [0xa0, 0x4f, 0x2e], // acacia
            5 => [0x50, 0x36, 0x24], // dark oak
            _ => [0x9c, 0x7d, 0x4e], // oak
        },
        6 => [0x62, 0x9e, 0x3c],
        12 => [0xdb, 0xd3, 0xa0],
        13 => [0x83, 0x7a, 0x76],
        15 => [0x9a, 0x7b, 0x69],
        16 => [0x4a, 0x4a, 0x4a],
        17 => match meta {
            1 => [0x4a, 0x35, 0x22],
            2 => [0xd8, 0xd0, 0xc0],
            3 => [0x5c, 0x42, 0x28],
            _ => [0x6b, 0x4f, 0x2f],
        },
        18 => match meta {
            1 => [0x3d, 0x5e, 0x2e],
            2 => [0x6f, 0x7d, 0x42],
            3 => [0x4f, 0x6e, 0x2a],
            _ => [0x4a, 0x7a, 0x2c],
        },
        20 => [0xc8, 0xe8, 0xf0],
        42 => [0xd8, 0xd8, 0xd8],
        // Stone slab reads as smooth stone; oak stairs as planks.
        ID_SLAB => [0x8a, 0x8a, 0x8a],
        45 => [0x96, 0x5a, 0x48],
        47 => [0x9c, 0x7d, 0x4e],
        49 => [0x1d, 0x18, 0x2c],
        50 => [0xf0, 0xc8, 0x50],
        ID_STAIRS => [0x9c, 0x7d, 0x4e],
        54 => [0x8a, 0x68, 0x3f],
        56 => [0x60, 0xc8, 0xc8],
        58 => [0xa0, 0x7a, 0x4a],
        61 => [0x78, 0x78, 0x78],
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

/// The swatch for an inventory stack: the block's top colour for placeable
/// block items (so granite, oak and slabs are distinct), and a small item
/// palette for tools and materials.
pub fn item_color(stack: ItemStack) -> [u8; 4] {
    if stack.is_empty() {
        return [0, 0, 0, 0];
    }
    if let Ok(meta) = u8::try_from(stack.damage())
        && let Some(state) = block_state(stack.item(), meta)
    {
        return face_color(Block::from_raw(state.raw()), Face::PosY);
    }
    let base = match stack.item() {
        ItemId::WOOD_PICKAXE | ItemId::WOOD_SWORD => [0xa8, 0x7a, 0x4e],
        ItemId::STONE_PICKAXE => [0x8a, 0x8a, 0x8a],
        ItemId::IRON_PICKAXE
        | ItemId::IRON_AXE
        | ItemId::IRON_SHOVEL
        | ItemId::IRON_SWORD
        | ItemId::IRON_HELMET
        | ItemId::IRON_INGOT => [0xd8, 0xd8, 0xe0],
        ItemId::DIAMOND_PICKAXE
        | ItemId::DIAMOND_SWORD
        | ItemId::DIAMOND_CHESTPLATE
        | ItemId::DIAMOND => [0x5c, 0xe0, 0xe0],
        ItemId::LEATHER_HELMET | ItemId::LEATHER_CHESTPLATE | ItemId::LEATHER => [0x9a, 0x62, 0x38],
        ItemId::COAL => [0x26, 0x26, 0x26],
        ItemId::APPLE => [0xd0, 0x30, 0x30],
        ItemId::WHEAT | ItemId::BREAD => [0xd0, 0xa8, 0x50],
        ItemId::STICK => [0x9c, 0x7d, 0x4e],
        ItemId::PAPER => [0xf0, 0xf0, 0xf0],
        ItemId::BOOK => [0x7a, 0x4a, 0x2a],
        ItemId::BRICK => [0xa8, 0x50, 0x40],
        ItemId::FLINT => [0x38, 0x38, 0x3a],
        ItemId::FLINT_AND_STEEL => [0xc0, 0xc0, 0xc0],
        _ => [0xff, 0x00, 0xff],
    };
    [base[0], base[1], base[2], 255]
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
    fn block_variants_have_distinct_swatches() {
        let stone = item_color(ItemStack::new(rscraft_items::ItemId::STONE, 1));
        let granite = item_color(ItemStack::with_meta(rscraft_items::ItemId::STONE, 1, 1));
        let diorite = item_color(ItemStack::with_meta(rscraft_items::ItemId::STONE, 1, 3));
        assert_ne!(stone, granite);
        assert_ne!(granite, diorite);
        assert_ne!(stone, diorite);
    }

    #[test]
    fn items_and_empty_stacks_get_a_swatch() {
        let pick = item_color(ItemStack::new(rscraft_items::ItemId::IRON_PICKAXE, 1));
        assert_eq!(pick[3], 255);
        assert_ne!(pick, [0xff, 0x00, 0xff, 255]);
        assert_eq!(
            item_color(ItemStack::new(rscraft_items::ItemId::STONE, 0))[3],
            0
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
