//! The surface pass: what the top few blocks of a column become.
//!
//! This is the part of generation 1.8 calls `replaceBlocksForBiome`, and it runs
//! after the stone is placed and before the caves are cut, in that order —
//! caves are allowed to cut through a grass surface and leave dirt hanging.
//!
//! # Matched
//!
//! * Bedrock is placed first, in its own pass over the bottom five layers, with
//!   the same "layer `y` is bedrock if `y <= nextInt(5)`" shape vanilla uses, so
//!   the floor is always solid at y=0 and ragged above it.
//! * The bottom five layers are the only ones 1.8 makes probabilistic.
//! * Each biome's top and filler blocks are that biome's: sand over sandstone in
//!   the desert, mycelium on mushrooms, snow on ice plains, hardened clay in the
//!   mesa, clay patches under water.
//! * Snow and ice appear in snowy biomes, on land and on water respectively.
//!
//! # Not matched
//!
//! Vanilla also runs ore and stone-variant passes (`generateOres`, the granite /
//! diorite / andesite blobs) and a per-biome sand-and-gravel depth rule; neither
//! is implemented here, so a generated chunk is stone, soil, water and caves
//! only. See `UNVERIFIED.md`.

use rscraft_world::Block;

use crate::biome::Biome;
use crate::blocks::{self, AIR};
use crate::random::JavaRandom;
use crate::{SEA_LEVEL, WORLD_HEIGHT, chunk_seed};

/// How deep the filler under the top block goes, at least.
const FILLER_MIN: i32 = 2;
/// How deep the bedrock layer reaches, at most.
const BEDROCK_LAYERS: i32 = 5;
/// Above this many sand blocks, the desert switches to sandstone.
const SAND_DEPTH: i32 = 3;

/// Places bedrock and surface blocks for one chunk, in vanilla's order.
pub struct Surface {
    random: JavaRandom,
}

impl Surface {
    /// The per-chunk generator, seeded with vanilla's
    /// `seed + x * 341873128712 + z * 132897987541` expression.
    pub fn new(world_seed: i64, chunk_x: i32, chunk_z: i32) -> Self {
        Self {
            random: JavaRandom::new(chunk_seed(world_seed, chunk_x, chunk_z)),
        }
    }

    /// Pass one: the bedrock floor.
    ///
    /// Runs over all 256 columns for y in `0..5`, drawing one bound per position,
    /// which is 1280 draws per chunk whether or not they all place a block.
    pub fn bedrock(&mut self, blocks: &mut [Block]) {
        for x in 0..crate::CHUNK_SIZE {
            for z in 0..crate::CHUNK_SIZE {
                for y in 0..BEDROCK_LAYERS {
                    let keep = y <= self.random.next_int_bound(BEDROCK_LAYERS);
                    if keep {
                        blocks[index(x, y as usize, z)] = blocks::BEDROCK;
                    }
                }
            }
        }
    }

    /// Pass two: one column's surface.
    ///
    /// `solid_y` is the top of the stone; everything above it up to
    /// [`SEA_LEVEL`] becomes water.
    pub fn column(
        &mut self,
        blocks: &mut [Block],
        x: usize,
        z: usize,
        solid_y: i32,
        biome: &Biome,
    ) {
        let solid_y = solid_y.clamp(1, WORLD_HEIGHT as i32 - 2);
        let underwater = solid_y < SEA_LEVEL;

        // Filler depth: the biome's own, nudged by one block per column.
        let depth = FILLER_MIN + biome.depth_bonus() + self.random.next_int_bound(2);

        // The surface block: the biome's dry top, or its underwater material.
        let top = if underwater {
            biome.underwater
        } else {
            biome.top
        };
        // A filler that is not the same as the top, so sand over sandstone works.
        let filler = if matches!(biome.id, 2 | 37..=39) {
            if depth > SAND_DEPTH {
                if biome.id == 2 {
                    blocks::SANDSTONE
                } else {
                    blocks::HARDENED_CLAY
                }
            } else {
                biome.filler
            }
        } else {
            biome.filler
        };

        // Anything above the surface is air up to sea level, then water.
        for y in (solid_y as usize + 1)..WORLD_HEIGHT {
            blocks[index(x, y, z)] = if (y as i32) <= SEA_LEVEL {
                if y as i32 == SEA_LEVEL && biome.is_snowy() {
                    blocks::ICE
                } else {
                    blocks::WATER
                }
            } else {
                AIR
            };
        }

        // The top block itself, then filler, then stone (already placed).
        blocks[index(x, solid_y as usize, z)] = top;
        for y in (solid_y - depth)..solid_y {
            if y <= 0 {
                continue;
            }
            blocks[index(x, y as usize, z)] = if y == solid_y - depth && underwater && biome.id == 7
            {
                blocks::CLAY
            } else {
                filler
            };
        }

        // Snow sits on top of a snowy land surface, not on water.
        if biome.is_snowy() && !underwater {
            let above = solid_y as usize + 1;
            if above < WORLD_HEIGHT && blocks[index(x, above, z)].is_air() {
                blocks[index(x, above, z)] = blocks::SNOW_LAYER;
            }
        }
    }
}

impl Biome {
    /// How many extra filler blocks this biome asks for, standing in for 1.8's
    /// per-biome `fillerBlockMetadata`.
    pub const fn depth_bonus(self) -> i32 {
        match self.id {
            // Deserts and mesas have deep sand and clay.
            2 | 37 | 38 | 39 => 2,
            // Beaches are thin.
            16..=18 => -1,
            _ => 0,
        }
    }
}

/// 1.8's block index inside a chunk: `(y << 8) | (z << 4) | x`.
#[inline]
pub const fn index(x: usize, y: usize, z: usize) -> usize {
    (y << 8) | (z << 4) | x
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CHUNK_SIZE;

    fn empty() -> Vec<Block> {
        vec![blocks::STONE; CHUNK_SIZE * WORLD_HEIGHT * CHUNK_SIZE]
    }

    fn biome(id: u8) -> &'static Biome {
        Biome::by_id(id).unwrap()
    }

    #[test]
    fn the_bottom_layer_is_always_bedrock() {
        let mut surface = Surface::new(1, 0, 0);
        let mut blocks = empty();
        surface.bedrock(&mut blocks);
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                assert_eq!(blocks[index(x, 0, z)], blocks::BEDROCK, "{x},{z}");
            }
        }
    }

    #[test]
    fn bedrock_is_ragged_above_the_bottom_layer() {
        let mut surface = Surface::new(1, 0, 0);
        let mut blocks = empty();
        surface.bedrock(&mut blocks);
        let mut air_above = 0;
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                for y in 1..BEDROCK_LAYERS as usize {
                    if !blocks[index(x, y, z)].is_air() && blocks[index(x, y, z)] == blocks::BEDROCK
                    {
                        air_above += 1;
                    }
                }
            }
        }
        // Some of the 4 upper layers must be bedrock and some must not be.
        let total = CHUNK_SIZE * CHUNK_SIZE * (BEDROCK_LAYERS as usize - 1);
        assert!(air_above > 0 && air_above < total, "{air_above} of {total}");
    }

    #[test]
    fn grass_over_dirt_on_a_plains_column() {
        let mut surface = Surface::new(1, 0, 0);
        let mut blocks = empty();
        surface.bedrock(&mut blocks);
        surface.column(&mut blocks, 3, 4, 70, biome(1));
        assert_eq!(blocks[index(3, 70, 4)], blocks::GRASS);
        assert_eq!(blocks[index(3, 69, 4)], blocks::DIRT);
        assert!(blocks[index(3, 71, 4)].is_air());
    }

    #[test]
    fn a_desert_is_sand_over_sandstone() {
        let mut surface = Surface::new(2, 0, 0);
        let mut blocks = empty();
        surface.bedrock(&mut blocks);
        surface.column(&mut blocks, 0, 0, 70, biome(2));
        assert_eq!(blocks[index(0, 70, 0)], blocks::SAND);
        // Deeper than the sand depth, so sandstone.
        assert_eq!(blocks[index(0, 66, 0)], blocks::SANDSTONE);
    }

    #[test]
    fn an_ocean_column_is_watered_to_sea_level() {
        let mut surface = Surface::new(3, 0, 0);
        let mut blocks = empty();
        surface.bedrock(&mut blocks);
        surface.column(&mut blocks, 0, 0, 50, biome(0));
        assert_eq!(blocks[index(0, 50, 0)], blocks::GRAVEL);
        for y in 51..=SEA_LEVEL as usize {
            assert_eq!(blocks[index(0, y, 0)], blocks::WATER, "y={y}");
        }
        assert!(blocks[index(0, SEA_LEVEL as usize + 1, 0)].is_air());
    }

    #[test]
    fn frozen_water_gets_an_ice_cap() {
        let mut surface = Surface::new(4, 0, 0);
        let mut blocks = empty();
        surface.bedrock(&mut blocks);
        surface.column(&mut blocks, 0, 0, 50, biome(10));
        assert_eq!(blocks[index(0, SEA_LEVEL as usize, 0)], blocks::ICE);
    }

    #[test]
    fn a_snowy_land_column_gets_snow_not_ice() {
        let mut surface = Surface::new(5, 0, 0);
        let mut blocks = empty();
        surface.bedrock(&mut blocks);
        surface.column(&mut blocks, 2, 2, 70, biome(12));
        assert_eq!(blocks[index(2, 70, 2)], blocks::SNOW);
        assert_eq!(blocks[index(2, 71, 2)], blocks::SNOW_LAYER);
    }

    #[test]
    fn the_mesa_is_hardened_clay_and_red_sand() {
        let mut surface = Surface::new(6, 0, 0);
        let mut blocks = empty();
        surface.bedrock(&mut blocks);
        surface.column(&mut blocks, 1, 1, 74, biome(37));
        assert_eq!(blocks[index(1, 74, 1)], blocks::RED_SAND);
        assert_eq!(blocks[index(1, 71, 1)], blocks::HARDENED_CLAY);
    }

    #[test]
    fn every_column_is_filled_from_the_surface_up() {
        // A column below sea level is capped by water; one above it is not.
        let mut surface = Surface::new(7, 3, 4);
        let mut blocks = empty();
        surface.bedrock(&mut blocks);
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                surface.column(&mut blocks, x, z, 60, biome(1));
            }
        }
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                assert_eq!(blocks[index(x, 60, z)], blocks::DIRT, "the underwater top");
                for y in 61..=SEA_LEVEL as usize {
                    assert_eq!(blocks[index(x, y, z)], blocks::WATER, "y={y}");
                }
                assert!(blocks[index(x, SEA_LEVEL as usize + 1, z)].is_air());
            }
        }

        // And a dry column has grass on top and nothing above it.
        let mut dry = empty();
        surface.bedrock(&mut dry);
        surface.column(&mut dry, 0, 0, 70, biome(1));
        assert_eq!(dry[index(0, 70, 0)], blocks::GRASS);
        assert!(dry[index(0, 71, 0)].is_air());
    }

    #[test]
    fn the_same_chunk_generates_the_same_surface() {
        let mut a = Surface::new(11, 2, -3);
        let mut b = Surface::new(11, 2, -3);
        let mut ba = empty();
        let mut bb = empty();
        a.bedrock(&mut ba);
        b.bedrock(&mut bb);
        assert_eq!(ba, bb);
        a.column(&mut ba, 0, 0, 68, biome(4));
        b.column(&mut bb, 0, 0, 68, biome(4));
        assert_eq!(ba, bb);
    }

    #[test]
    fn a_different_chunk_gets_a_different_bedrock_floor() {
        // If the per-chunk seed were not mixed in, every chunk would have an
        // identical floor, which is the classic seeding bug.
        let mut a = Surface::new(11, 0, 0);
        let mut b = Surface::new(11, 1, 0);
        let mut ba = empty();
        let mut bb = empty();
        a.bedrock(&mut ba);
        b.bedrock(&mut bb);
        assert_ne!(ba, bb);
    }
}
