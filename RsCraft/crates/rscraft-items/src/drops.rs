//! 1.8.9 block drops.
//!
//! The values here were read from the decompiled 1.8.9 classes, not inferred:
//!
//! * `BlockStone.func_180660_a`: the `STONE` variant drops cobblestone; every
//!   other stone variant drops stone.
//! * `BlockGrass` delegates to dirt's default drop, so grass drops dirt.
//! * `BlockOre` drops coal from coal ore and diamond from diamond ore; iron ore
//!   uses the default (the ore block itself).
//! * `BlockGravel`: flint when `nextInt(10 - fortune*3) == 0`, otherwise gravel.
//!   The table is the unenchanted 1/10 case.
//! * `BlockLeaves`/`BlockOldLeaf`: a 1/20 sapling roll followed by a 1/200 apple
//!   roll, with the apple only for oak leaves. The table models oak only.
//! * `BlockBookshelf.quantityDropped` is 3 and its item is a book.
//! * `BlockGlass` drops nothing.
//! * All other blocks in this table use `Block.getDrops`' default: the block's
//!   own item form, one item.
//!
//! Not modelled: Silk Touch, Fortune and shears (except as noted above), the
//! `BlockOldLeaf` jungle sapling rate, metadata-specific leaf variants, and the
//! contents of a chest (those are tile-entity data, not a block drop). The
//! [`DropTable::certainty`] field flags the tables whose coverage differs from
//! vanilla; all recorded numbers themselves match the jar.

use crate::Certainty;
use crate::block::{block, blocks};
use crate::item::ItemId;
use crate::mining::can_harvest;
use crate::stack::ItemStack;

/// What metadata a drop choice carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropMeta {
    /// A fixed metadata value (usually `0`).
    Fixed(u8),
    /// The source block's metadata, so granite stays granite, oak stays oak.
    Source,
}

/// One possible item from a drop group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeightedDrop {
    pub item: ItemId,
    pub count: u8,
    /// Relative weight against the other choices and the group's
    /// [`DropGroup::empty_weight`].
    pub weight: u32,
    pub meta: DropMeta,
}

/// One roll: either one of `choices`, or nothing with probability
/// `empty_weight / (sum(weights) + empty_weight)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DropGroup {
    pub choices: &'static [WeightedDrop],
    pub empty_weight: u32,
}

impl DropGroup {
    /// Total weight of the group, including the no-drop outcome.
    pub const fn total_weight(self) -> u32 {
        let mut total = self.empty_weight;
        let mut index = 0;
        while index < self.choices.len() {
            total += self.choices[index].weight;
            index += 1;
        }
        total
    }
}

/// The drop rolls for one block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DropTable {
    pub groups: &'static [DropGroup],
    pub certainty: Certainty,
}

const fn drop(item: ItemId, count: u8) -> WeightedDrop {
    WeightedDrop {
        item,
        count,
        weight: 1,
        meta: DropMeta::Fixed(0),
    }
}

const fn drop_source(item: ItemId, count: u8) -> WeightedDrop {
    WeightedDrop {
        item,
        count,
        weight: 1,
        meta: DropMeta::Source,
    }
}

const fn weighted(item: ItemId, count: u8, weight: u32) -> WeightedDrop {
    WeightedDrop {
        item,
        count,
        weight,
        meta: DropMeta::Fixed(0),
    }
}

const fn weighted_source(item: ItemId, count: u8, weight: u32) -> WeightedDrop {
    WeightedDrop {
        item,
        count,
        weight,
        meta: DropMeta::Source,
    }
}

const fn group(choices: &'static [WeightedDrop], empty_weight: u32) -> DropGroup {
    DropGroup {
        choices,
        empty_weight,
    }
}

const fn table(groups: &'static [DropGroup]) -> DropTable {
    DropTable {
        groups,
        certainty: Certainty::Certain,
    }
}

const fn uncertain_table(groups: &'static [DropGroup], reason: &'static str) -> DropTable {
    DropTable {
        groups,
        certainty: Certainty::Uncertain(reason),
    }
}

static GRASS_DROPS: DropTable = table(&[group(&[drop(ItemId::DIRT, 1)], 0)]);
static SELF_DIRT: DropTable = table(&[group(&[drop(ItemId::DIRT, 1)], 0)]);
static SELF_COBBLESTONE: DropTable = table(&[group(&[drop(ItemId::COBBLESTONE, 1)], 0)]);
static SELF_PLANKS: DropTable = table(&[group(&[drop_source(ItemId::PLANKS, 1)], 0)]);
static SELF_SAND: DropTable = table(&[group(&[drop(ItemId::SAND, 1)], 0)]);
static SELF_IRON_ORE: DropTable = table(&[group(&[drop(ItemId::IRON_ORE, 1)], 0)]);
static COAL_ORE_DROPS: DropTable = table(&[group(&[drop(ItemId::COAL, 1)], 0)]);
static SELF_LOG: DropTable = table(&[group(&[drop_source(ItemId::LOG, 1)], 0)]);
static SELF_IRON_BLOCK: DropTable = table(&[group(&[drop(ItemId::IRON_BLOCK, 1)], 0)]);
static SELF_BRICKS: DropTable = table(&[group(&[drop(ItemId::BRICKS, 1)], 0)]);
static SELF_OBSIDIAN: DropTable = table(&[group(&[drop(ItemId::OBSIDIAN, 1)], 0)]);
static SELF_TORCH: DropTable = table(&[group(&[drop(ItemId::TORCH, 1)], 0)]);
static SELF_CHEST: DropTable = table(&[group(&[drop(ItemId::CHEST, 1)], 0)]);
static DIAMOND_ORE_DROPS: DropTable = table(&[group(&[drop(ItemId::DIAMOND, 1)], 0)]);
static SELF_CRAFTING_TABLE: DropTable = table(&[group(&[drop(ItemId::CRAFTING_TABLE, 1)], 0)]);
static SELF_FURNACE: DropTable = table(&[group(&[drop(ItemId::FURNACE, 1)], 0)]);
static SELF_SAPLING: DropTable = table(&[group(&[drop_source(ItemId::SAPLING, 1)], 0)]);
static SELF_SLAB: DropTable = table(&[group(&[drop_source(ItemId::SLAB, 1)], 0)]);
static SELF_STAIRS: DropTable = table(&[group(&[drop_source(ItemId::STAIRS, 1)], 0)]);

static STONE: DropTable = table(&[group(&[drop(ItemId::COBBLESTONE, 1)], 0)]);
/// Granite, diorite, andesite and the polished variants drop stone themselves.
static STONE_VARIANTS: DropTable = table(&[group(&[drop_source(ItemId::STONE, 1)], 0)]);
static NONE: DropTable = table(&[]);

static GRAVEL: DropTable = uncertain_table(
    &[group(
        &[
            weighted(ItemId::GRAVEL, 1, 9),
            weighted(ItemId::FLINT, 1, 1),
        ],
        0,
    )],
    "the 1/10 flint chance is the unenchanted value; Fortune and Silk Touch are not modelled",
);

static LEAVES: DropTable = uncertain_table(
    &[
        group(&[weighted_source(ItemId::SAPLING, 1, 1)], 19),
        group(&[weighted(ItemId::APPLE, 1, 1)], 199),
    ],
    "only oak leaves (sapling 1/20, apple 1/200) are modelled; other wood types, \
     Fortune and shears differ",
);

static BOOKSHELF: DropTable = table(&[group(&[drop(ItemId::BOOK, 3)], 0)]);

/// Every block's drop table, keyed by block id.
pub static TABLES: &[(ItemId, DropTable)] = &[
    (ItemId::STONE, STONE),
    (ItemId::GRASS, GRASS_DROPS),
    (ItemId::DIRT, SELF_DIRT),
    (ItemId::COBBLESTONE, SELF_COBBLESTONE),
    (ItemId::PLANKS, SELF_PLANKS),
    (ItemId::SAPLING, SELF_SAPLING),
    (ItemId::BEDROCK, NONE),
    (ItemId::SAND, SELF_SAND),
    (ItemId::GRAVEL, GRAVEL),
    (ItemId::IRON_ORE, SELF_IRON_ORE),
    (ItemId::COAL_ORE, COAL_ORE_DROPS),
    (ItemId::LOG, SELF_LOG),
    (ItemId::LEAVES, LEAVES),
    (ItemId::GLASS, NONE),
    (ItemId::IRON_BLOCK, SELF_IRON_BLOCK),
    (ItemId::SLAB, SELF_SLAB),
    (ItemId::BRICKS, SELF_BRICKS),
    (ItemId::STAIRS, SELF_STAIRS),
    (ItemId::BOOKSHELF, BOOKSHELF),
    (ItemId::OBSIDIAN, SELF_OBSIDIAN),
    (ItemId::TORCH, SELF_TORCH),
    (ItemId::CHEST, SELF_CHEST),
    (ItemId::DIAMOND_ORE, DIAMOND_ORE_DROPS),
    (ItemId::CRAFTING_TABLE, SELF_CRAFTING_TABLE),
    (ItemId::FURNACE, SELF_FURNACE),
];

/// The drop table for a block id and metadata value.
///
/// Stone is the one table with a metadata split: metadata 0 is normal stone
/// and drops cobblestone, while 1..=6 are granite/diorite/andesite and drop
/// stone with their metadata preserved.
pub fn block_drops(id: ItemId, meta: u8) -> Option<&'static DropTable> {
    if id == ItemId::STONE {
        return Some(match meta {
            0 => &STONE,
            1..=6 => &STONE_VARIANTS,
            _ => &NONE,
        });
    }
    TABLES
        .iter()
        .find(|(block_id, _)| *block_id == id)
        .map(|(_, table)| table)
}

/// Roll the block's drops with the held stack and a caller-supplied random
/// source.
///
/// `rng` is called once per drop group and must return a value; `value % total`
/// selects a choice. A block that needs a tool and has none (stone by hand, an
/// iron ore with a wooden pickaxe) returns no drops, because 1.8's
/// `canHarvestBlock` fails even though the block can still be broken (a
/// diamond ore with a stone pickaxe is an example). An unknown id, glass,
/// bedrock and air all return an empty vector.
pub fn roll_drops(
    block_id: ItemId,
    block_meta: u8,
    held: Option<ItemStack>,
    mut rng: impl FnMut() -> u32,
) -> Vec<ItemStack> {
    let Some(facts) = block(block_id) else {
        return Vec::new();
    };
    if !can_harvest(facts, held.as_ref()) {
        return Vec::new();
    }
    let Some(drop_table) = block_drops(block_id, block_meta) else {
        return Vec::new();
    };

    let mut drops = Vec::new();
    for roll_group in drop_table.groups {
        let total = roll_group.total_weight();
        if total == 0 {
            continue;
        }
        let mut roll = rng() % total;
        for choice in roll_group.choices {
            if roll < choice.weight {
                let meta = match choice.meta {
                    DropMeta::Fixed(meta) => meta,
                    DropMeta::Source => block_meta,
                };
                drops.push(ItemStack::with_meta(
                    choice.item,
                    choice.count,
                    u16::from(meta),
                ));
                break;
            }
            roll -= choice.weight;
        }
        // Anything left over is the group's empty outcome; `empty_weight`
        // occupies the end of the range, after all item choices.
    }
    drops
}

/// Drop tables whose coverage differs from vanilla, with the reason.
pub fn uncertain() -> impl Iterator<Item = (&'static str, &'static str)> {
    TABLES.iter().filter_map(|(id, table)| {
        table
            .certainty
            .reason()
            .map(|reason| (crate::name(*id), reason))
    })
}

/// Every block in the block table has a drop table. Exposed for tests and for
/// callers that want to validate a data pack.
pub fn missing_tables() -> Vec<ItemId> {
    blocks()
        .iter()
        .filter(|facts| block_drops(facts.id, 0).is_none())
        .map(|facts| facts.id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::block;

    fn hand() -> Option<ItemStack> {
        None
    }

    fn held(id: ItemId) -> Option<ItemStack> {
        Some(ItemStack::new(id, 1))
    }

    fn zero() -> u32 {
        0
    }

    #[test]
    fn every_block_has_a_drop_table() {
        assert!(missing_tables().is_empty());
        assert_eq!(TABLES.len(), blocks().len());
        let mut ids: Vec<u16> = TABLES.iter().map(|(id, _)| id.get()).collect();
        let before = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), before, "duplicate block id in TABLES");
    }

    #[test]
    fn stone_needs_a_pickaxe_and_drops_cobblestone() {
        assert_eq!(
            roll_drops(ItemId::STONE, 0, held(ItemId::IRON_PICKAXE), zero),
            vec![ItemStack::new(ItemId::COBBLESTONE, 1)]
        );
        assert_eq!(
            roll_drops(ItemId::STONE, 0, held(ItemId::WOOD_PICKAXE), zero),
            vec![ItemStack::new(ItemId::COBBLESTONE, 1)],
            "stone only needs a wooden pickaxe"
        );
        assert!(roll_drops(ItemId::STONE, 0, hand(), zero).is_empty());
    }

    #[test]
    fn grass_and_dirt_drop_dirt_by_hand() {
        assert_eq!(
            roll_drops(ItemId::GRASS, 0, hand(), zero),
            vec![ItemStack::new(ItemId::DIRT, 1)]
        );
        assert_eq!(
            roll_drops(ItemId::DIRT, 0, hand(), zero),
            vec![ItemStack::new(ItemId::DIRT, 1)]
        );
        // Shovel or not, dirt always drops itself.
        assert_eq!(
            roll_drops(ItemId::DIRT, 0, held(ItemId::IRON_SHOVEL), zero),
            vec![ItemStack::new(ItemId::DIRT, 1)]
        );
    }

    #[test]
    fn ores_drop_their_item_only_with_the_right_tier() {
        assert_eq!(
            roll_drops(ItemId::COAL_ORE, 0, held(ItemId::WOOD_PICKAXE), zero),
            vec![ItemStack::new(ItemId::COAL, 1)]
        );
        assert_eq!(
            roll_drops(ItemId::DIAMOND_ORE, 0, held(ItemId::IRON_PICKAXE), zero),
            vec![ItemStack::new(ItemId::DIAMOND, 1)]
        );
        assert_eq!(
            roll_drops(ItemId::IRON_ORE, 0, held(ItemId::STONE_PICKAXE), zero),
            vec![ItemStack::new(ItemId::IRON_ORE, 1)]
        );
        assert!(
            roll_drops(ItemId::DIAMOND_ORE, 0, held(ItemId::STONE_PICKAXE), zero).is_empty(),
            "a stone pickaxe is below diamond ore's harvest level"
        );
    }

    #[test]
    fn gravel_is_nine_parts_gravel_to_one_flint() {
        // roll 0..=8 -> gravel, 9 -> flint (total weight 10).
        assert_eq!(
            roll_drops(ItemId::GRAVEL, 0, hand(), || 0),
            vec![ItemStack::new(ItemId::GRAVEL, 1)]
        );
        assert_eq!(
            roll_drops(ItemId::GRAVEL, 0, hand(), || 8),
            vec![ItemStack::new(ItemId::GRAVEL, 1)]
        );
        assert_eq!(
            roll_drops(ItemId::GRAVEL, 0, hand(), || 9),
            vec![ItemStack::new(ItemId::FLINT, 1)]
        );
    }

    #[test]
    fn oak_leaves_roll_sapling_then_apple_independently() {
        // Sapling group roll 0, apple group roll 0.
        let mut rolls = [0u32, 0].into_iter();
        assert_eq!(
            roll_drops(ItemId::LEAVES, 0, hand(), || rolls.next().unwrap()),
            vec![
                ItemStack::new(ItemId::SAPLING, 1),
                ItemStack::new(ItemId::APPLE, 1)
            ]
        );

        // Sapling roll 1 misses (1..=19), apple roll 0 hits.
        let mut rolls = [1u32, 0].into_iter();
        assert_eq!(
            roll_drops(ItemId::LEAVES, 0, hand(), || rolls.next().unwrap()),
            vec![ItemStack::new(ItemId::APPLE, 1)]
        );

        // Rolls 19 and 199 both miss.
        let mut rolls = [19u32, 199].into_iter();
        assert!(roll_drops(ItemId::LEAVES, 0, hand(), || rolls.next().unwrap()).is_empty());
    }

    #[test]
    fn bookshelf_drops_three_books() {
        assert_eq!(
            roll_drops(ItemId::BOOKSHELF, 0, held(ItemId::IRON_AXE), zero),
            vec![ItemStack::new(ItemId::BOOK, 3)]
        );
        // Bookshelves do not require a tool to drop.
        assert_eq!(
            roll_drops(ItemId::BOOKSHELF, 0, hand(), zero),
            vec![ItemStack::new(ItemId::BOOK, 3)]
        );
    }

    #[test]
    fn glass_bedrock_and_unknown_blocks_drop_nothing() {
        for id in [ItemId::GLASS, ItemId::BEDROCK, ItemId::new(999)] {
            assert!(
                roll_drops(id, 0, held(ItemId::DIAMOND_PICKAXE), zero).is_empty(),
                "{id} should drop nothing"
            );
        }
    }

    #[test]
    fn simple_blocks_drop_themselves() {
        for id in [
            ItemId::COBBLESTONE,
            ItemId::PLANKS,
            ItemId::SAND,
            ItemId::LOG,
            ItemId::IRON_BLOCK,
            ItemId::BRICKS,
            ItemId::OBSIDIAN,
            ItemId::TORCH,
            ItemId::CHEST,
            ItemId::CRAFTING_TABLE,
            ItemId::FURNACE,
            ItemId::SAPLING,
        ] {
            let facts = block(id).unwrap();
            let tool = facts
                .tool
                .map(|_| ItemStack::new(ItemId::DIAMOND_PICKAXE, 1));
            assert_eq!(
                roll_drops(id, 0, tool, zero),
                vec![ItemStack::new(id, 1)],
                "{id}"
            );
        }
    }

    #[test]
    fn drop_tables_that_differ_from_vanilla_say_why() {
        let flagged: Vec<_> = uncertain().collect();
        assert_eq!(flagged.len(), 2);
        for (name, reason) in flagged {
            assert!(!reason.trim().is_empty(), "{name} has no reason");
        }
        assert!(uncertain().any(|(name, _)| name == "gravel"));
        assert!(uncertain().any(|(name, _)| name == "leaves"));
    }

    #[test]
    fn stone_variants_keep_granite_and_friends() {
        for meta in 1..=6 {
            assert_eq!(
                roll_drops(ItemId::STONE, meta, held(ItemId::IRON_PICKAXE), zero),
                vec![ItemStack::with_meta(ItemId::STONE, 1, u16::from(meta))],
                "stone meta {meta}"
            );
        }
        assert!(
            roll_drops(ItemId::STONE, 7, held(ItemId::IRON_PICKAXE), zero).is_empty(),
            "meta 7 is not a 1.8 stone variant"
        );
    }

    #[test]
    fn wood_and_partial_block_variants_keep_their_metadata() {
        for (id, meta) in [
            (ItemId::LOG, 2),
            (ItemId::PLANKS, 4),
            (ItemId::SAPLING, 5),
            (ItemId::SLAB, 10),
            (ItemId::STAIRS, 13),
        ] {
            let facts = block(id).unwrap();
            let tool = facts
                .tool
                .map(|_| ItemStack::new(ItemId::DIAMOND_PICKAXE, 1));
            assert_eq!(
                roll_drops(id, meta, tool, zero),
                vec![ItemStack::with_meta(id, 1, u16::from(meta))],
                "{id} meta {meta}"
            );
        }
    }

    #[test]
    fn a_granite_drop_round_trips_through_the_placement_bridge() {
        use crate::block::BlockState;

        let drops = roll_drops(ItemId::STONE, 1, held(ItemId::IRON_PICKAXE), zero);
        assert_eq!(drops.len(), 1);
        let state = BlockState::from_stack(drops[0]).expect("granite is placeable");
        assert_eq!(state.block, ItemId::STONE);
        assert_eq!(state.meta, 1);
        assert_eq!(state.raw(), (1 << 4) | 1);
    }

    #[test]
    fn leaf_saplings_take_the_leaf_metadata_but_apples_do_not() {
        let mut rolls = [0u32, 0].into_iter();
        assert_eq!(
            roll_drops(ItemId::LEAVES, 2, hand(), || rolls.next().unwrap()),
            vec![
                ItemStack::with_meta(ItemId::SAPLING, 1, 2),
                ItemStack::new(ItemId::APPLE, 1)
            ]
        );
    }
}
