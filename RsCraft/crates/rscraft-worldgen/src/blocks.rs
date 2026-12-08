//! The block ids this generator writes, as 1.8.9 numbered them.
//!
//! A block is `id << 4 | meta`, so everything here is either a plain id or an
//! id/meta pair. Only overworld blocks that generation actually places are
//! listed; there are no items, no block entities and no states.

use rscraft_world::Block;

pub const ID_AIR: u16 = 0;
pub const ID_STONE: u16 = 1;
pub const ID_GRASS: u16 = 2;
pub const ID_DIRT: u16 = 3;
pub const ID_COBBLESTONE: u16 = 4;
pub const ID_BEDROCK: u16 = 7;
pub const ID_FLOWING_WATER: u16 = 8;
pub const ID_WATER: u16 = 9;
pub const ID_SAND: u16 = 12;
pub const ID_GRAVEL: u16 = 13;
pub const ID_SANDSTONE: u16 = 24;
pub const ID_SNOW_LAYER: u16 = 78;
pub const ID_ICE: u16 = 79;
pub const ID_SNOW: u16 = 80;
pub const ID_CLAY: u16 = 82;
pub const ID_MYCELIUM: u16 = 110;
pub const ID_HARDENED_CLAY: u16 = 172;
pub const ID_STAINED_HARDENED_CLAY: u16 = 159;

pub const AIR: Block = Block::new(ID_AIR, 0);
pub const STONE: Block = Block::new(ID_STONE, 0);
pub const GRASS: Block = Block::new(ID_GRASS, 0);
pub const DIRT: Block = Block::new(ID_DIRT, 0);
pub const COBBLESTONE: Block = Block::new(ID_COBBLESTONE, 0);
pub const BEDROCK: Block = Block::new(ID_BEDROCK, 0);
pub const WATER: Block = Block::new(ID_WATER, 0);
pub const FLOWING_WATER: Block = Block::new(ID_FLOWING_WATER, 0);
pub const SAND: Block = Block::new(ID_SAND, 0);
pub const RED_SAND: Block = Block::new(ID_SAND, 1);
pub const GRAVEL: Block = Block::new(ID_GRAVEL, 0);
pub const SANDSTONE: Block = Block::new(ID_SANDSTONE, 0);
pub const SNOW_LAYER: Block = Block::new(ID_SNOW_LAYER, 0);
pub const ICE: Block = Block::new(ID_ICE, 0);
pub const SNOW: Block = Block::new(ID_SNOW, 0);
pub const CLAY: Block = Block::new(ID_CLAY, 0);
pub const MYCELIUM: Block = Block::new(ID_MYCELIUM, 0);
pub const HARDENED_CLAY: Block = Block::new(ID_HARDENED_CLAY, 0);

/// 1.8's stone variants are metadata on stone, not ids of their own.
pub const GRANITE: Block = Block::new(ID_STONE, 1);
pub const DIORITE: Block = Block::new(ID_STONE, 3);
pub const ANDESITE: Block = Block::new(ID_STONE, 5);

/// 1.8's `podzol`, which is metadata on dirt.
pub const PODZOL: Block = Block::new(ID_DIRT, 2);

/// 1.8's stained clay colours used by the mesa: orange, yellow, red and the
/// plain hardened clay that makes up most of it.
pub const ORANGE_CLAY: Block = Block::new(ID_STAINED_HARDENED_CLAY, 1);
pub const YELLOW_CLAY: Block = Block::new(ID_STAINED_HARDENED_CLAY, 4);
pub const RED_CLAY: Block = Block::new(ID_STAINED_HARDENED_CLAY, 14);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_round_trip_through_the_packed_form() {
        for (block, id, meta) in [
            (STONE, 1u16, 0u8),
            (GRASS, 2, 0),
            (BEDROCK, 7, 0),
            (WATER, 9, 0),
            (RED_SAND, 12, 1),
            (GRANITE, 1, 1),
            (PODZOL, 3, 2),
            (ORANGE_CLAY, 159, 1),
        ] {
            assert_eq!(block.id(), id, "{block:?}");
            assert_eq!(block.meta(), meta, "{block:?}");
        }
    }

    #[test]
    fn air_is_zero_so_a_cleared_chunk_is_empty() {
        assert_eq!(AIR.raw(), 0);
        assert!(AIR.is_air());
    }

    #[test]
    fn water_is_not_air_but_these_ids_agree_with_rscraft_world() {
        // The five blocks rscraft-world defines must keep the same numbers, or
        // the renderer will paint the wrong colour.
        assert_eq!(STONE.raw(), rscraft_world::Block::STONE.raw());
        assert_eq!(GRASS.raw(), rscraft_world::Block::GRASS.raw());
        assert_eq!(DIRT.raw(), rscraft_world::Block::DIRT.raw());
        assert_eq!(BEDROCK.raw(), rscraft_world::Block::BEDROCK.raw());
        assert_eq!(AIR.raw(), rscraft_world::Block::AIR.raw());
    }
}
