//! Block facts: hardness, the tool that speeds them up, and the tier needed
//! to get a drop.
//!
//! 1.8.9 has no per-state property map. A block has one hardness and one
//! material, and `Material.requiresTool()` decides whether a bare hand can
//! harvest it. That is all the mining code needs. Blast resistance and light
//! are not recorded because nothing in this milestone reads them.

use crate::Certainty;
use crate::item::{ItemId, ToolKind};
use crate::stack::ItemStack;

/// Everything the mining formula needs about a block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlockFacts {
    pub id: ItemId,
    pub name: &'static str,
    /// 1.8 `getBlockHardness`. Negative means unbreakable (bedrock).
    pub hardness: f32,
    /// The tool whose speed applies. `None` means no tool is faster than the
    /// hand (glass, torch); a sword's or shears' special cases are not modelled.
    pub tool: Option<ToolKind>,
    /// The tool tier level needed when [`Self::requires_tool`] is set.
    pub harvest_level: u8,
    /// 1.8 `Material.isToolNotRequired()` inverted: `true` means a bare hand
    /// breaks it but gets no drop.
    pub requires_tool: bool,
    pub certainty: Certainty,
}

impl BlockFacts {
    pub const fn is_unbreakable(self) -> bool {
        self.hardness < 0.0
    }

    /// Whether a tool of this kind and tier can speed this block up and
    /// harvest it.
    pub const fn accepts_tool(self, kind: ToolKind, tier: crate::item::ToolTier) -> bool {
        match self.tool {
            Some(mine) => matches_tool(mine, kind) && tier.level() >= self.harvest_level,
            None => false,
        }
    }
}

const fn matches_tool(a: ToolKind, b: ToolKind) -> bool {
    matches!(
        (a, b),
        (ToolKind::Pickaxe, ToolKind::Pickaxe)
            | (ToolKind::Axe, ToolKind::Axe)
            | (ToolKind::Shovel, ToolKind::Shovel)
            | (ToolKind::Sword, ToolKind::Sword)
            | (ToolKind::Hoe, ToolKind::Hoe)
    )
}

const fn facts(
    id: ItemId,
    name: &'static str,
    hardness: f32,
    tool: Option<ToolKind>,
    harvest_level: u8,
    requires_tool: bool,
) -> BlockFacts {
    BlockFacts {
        id,
        name,
        hardness,
        tool,
        harvest_level,
        requires_tool,
        certainty: Certainty::Certain,
    }
}

const fn uncertain(mut facts: BlockFacts, reason: &'static str) -> BlockFacts {
    facts.certainty = Certainty::Uncertain(reason);
    facts
}

/// The 25 blocks this first table defines.
///
/// Hardness and harvest levels are 1.8.9's `Block` constructor values. Wood
/// material blocks do not call `setHarvestLevel("axe")`, but an axe is still
/// their fast tool (1.8 computes tool speed from the block material), which is
/// why [`BlockFacts::tool`] is `Axe` for them.
pub static BLOCKS: &[BlockFacts] = &[
    facts(
        ItemId::STONE,
        "stone",
        1.5,
        Some(ToolKind::Pickaxe),
        0,
        true,
    ),
    facts(
        ItemId::GRASS,
        "grass",
        0.6,
        Some(ToolKind::Shovel),
        0,
        false,
    ),
    facts(ItemId::DIRT, "dirt", 0.5, Some(ToolKind::Shovel), 0, false),
    facts(
        ItemId::COBBLESTONE,
        "cobblestone",
        2.0,
        Some(ToolKind::Pickaxe),
        0,
        true,
    ),
    facts(ItemId::PLANKS, "planks", 2.0, Some(ToolKind::Axe), 0, false),
    facts(ItemId::SAPLING, "sapling", 0.0, None, 0, false),
    facts(ItemId::BEDROCK, "bedrock", -1.0, None, 0, false),
    facts(ItemId::SAND, "sand", 0.5, Some(ToolKind::Shovel), 0, false),
    facts(
        ItemId::GRAVEL,
        "gravel",
        0.6,
        Some(ToolKind::Shovel),
        0,
        false,
    ),
    facts(
        ItemId::IRON_ORE,
        "iron_ore",
        3.0,
        Some(ToolKind::Pickaxe),
        1,
        true,
    ),
    facts(
        ItemId::COAL_ORE,
        "coal_ore",
        3.0,
        Some(ToolKind::Pickaxe),
        0,
        true,
    ),
    facts(ItemId::LOG, "log", 2.0, Some(ToolKind::Axe), 0, false),
    facts(ItemId::LEAVES, "leaves", 0.2, None, 0, false),
    uncertain(
        facts(ItemId::GLASS, "glass", 0.3, None, 0, false),
        "1.8.9 glass drops nothing without Silk Touch; this table records only \
         the hardness and hand-break speed, so \"harvestable\" does not imply a drop",
    ),
    facts(
        ItemId::IRON_BLOCK,
        "iron_block",
        5.0,
        Some(ToolKind::Pickaxe),
        1,
        true,
    ),
    facts(
        ItemId::SLAB,
        "stone_slab",
        2.0,
        Some(ToolKind::Pickaxe),
        0,
        true,
    ),
    facts(
        ItemId::BRICKS,
        "bricks",
        2.0,
        Some(ToolKind::Pickaxe),
        0,
        true,
    ),
    facts(
        ItemId::STAIRS,
        "oak_stairs",
        2.0,
        Some(ToolKind::Axe),
        0,
        false,
    ),
    uncertain(
        facts(
            ItemId::BOOKSHELF,
            "bookshelf",
            1.5,
            Some(ToolKind::Axe),
            0,
            false,
        ),
        "1.8.9 does not call setHarvestLevel(\"axe\") on this block; the axe is \
         inferred from Material.wood, which is what makes an axe faster",
    ),
    facts(
        ItemId::OBSIDIAN,
        "obsidian",
        50.0,
        Some(ToolKind::Pickaxe),
        3,
        true,
    ),
    uncertain(
        facts(ItemId::TORCH, "torch", 0.0, None, 0, false),
        "hardness 0.0 is recorded as 0 break ticks; 1.8's client may still \
         spend one tick before the progress check passes",
    ),
    uncertain(
        facts(ItemId::CHEST, "chest", 2.5, Some(ToolKind::Axe), 0, false),
        "1.8.9 does not call setHarvestLevel(\"axe\") on this block; the axe is \
         inferred from Material.wood, which is what makes an axe faster",
    ),
    facts(
        ItemId::DIAMOND_ORE,
        "diamond_ore",
        3.0,
        Some(ToolKind::Pickaxe),
        2,
        true,
    ),
    uncertain(
        facts(
            ItemId::CRAFTING_TABLE,
            "crafting_table",
            2.5,
            Some(ToolKind::Axe),
            0,
            false,
        ),
        "1.8.9 does not call setHarvestLevel(\"axe\") on this block; the axe is \
         inferred from Material.wood, which is what makes an axe faster",
    ),
    facts(
        ItemId::FURNACE,
        "furnace",
        3.5,
        Some(ToolKind::Pickaxe),
        0,
        true,
    ),
];

/// A placeable block state: the block id plus its 1.8 metadata nibble.
///
/// [`ItemStack::damage`] carries metadata for block items (and durability for
/// tools/armour), so this is the bridge between an inventory stack and a world
/// block. Use [`block_state`] for a raw item/meta pair, or
/// [`BlockState::from_stack`] when the stack is a block item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BlockState {
    pub block: ItemId,
    pub meta: u8,
}

impl BlockState {
    /// The packed `id << 4 | meta` value, the same layout as
    /// `rscraft_world::Block`.
    pub const fn raw(self) -> u16 {
        (self.block.get() << 4) | (self.meta as u16 & 0x000f)
    }

    /// The block state a stack would place, or `None` when the item is not a
    /// placeable block (or carries metadata the block does not have).
    pub fn from_stack(stack: ItemStack) -> Option<Self> {
        let meta = u8::try_from(stack.damage()).ok()?;
        block_state(stack.item(), meta)
    }
}

/// The highest metadata value a block variant table defines.
///
/// These ranges are 1.8's variant counts: stone has granite/diorite/andesite
/// and the polished forms in `0..=6`, planks `0..=5`, saplings `0..=5`, old
/// logs and leaves `0..=3`, and slabs/stairs use all four metadata bits. Other
/// blocks in this table are meta-less (`0`).
const fn max_meta(id: ItemId) -> u8 {
    match id.get() {
        1 => 6,
        5 => 5,
        6 => 5,
        17 | 18 => 3,
        44 | 53 => 15,
        _ => 0,
    }
}

/// Map an item id and metadata value to a placeable [`BlockState`].
///
/// This is the bridge the game uses for both placement and drops: a granite
/// stack carries damage/metadata 1, places stone meta 1, and the drop comes back
/// as the same stack.
///
/// A block item reuses its block id, so `block_state(ItemId::STONE, 1)` is
/// granite and keeps that metadata through placement and drops. Items that have
/// no block form (tools, coal, apples, …) return `None`, as does metadata
/// outside the block's variant range.
pub fn block_state(item: ItemId, meta: u8) -> Option<BlockState> {
    let facts = block(item)?;
    if meta > max_meta(facts.id) {
        return None;
    }
    Some(BlockState {
        block: facts.id,
        meta,
    })
}

/// The block table.
pub fn blocks() -> &'static [BlockFacts] {
    BLOCKS
}

/// Look a block up by id. Item ids are not in this table.
pub fn block(id: ItemId) -> Option<&'static BlockFacts> {
    BLOCKS.iter().find(|facts| facts.id == id).or_else(|| {
        crate::generated::BLOCK_FACTS_ALL
            .iter()
            .find(|facts| facts.id == id)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::ToolTier;

    #[test]
    fn block_ids_are_unique_and_below_the_item_range() {
        let mut ids: Vec<u16> = BLOCKS.iter().map(|b| b.id.get()).collect();
        ids.sort_unstable();
        let before = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), before, "duplicate block id in BLOCKS");
        assert!(
            ids.iter().all(|&id| id < 256),
            "a block id is in item range"
        );
    }

    #[test]
    fn only_bedrock_is_unbreakable() {
        let unbreakable: Vec<_> = BLOCKS
            .iter()
            .filter(|b| b.is_unbreakable())
            .map(|b| b.name)
            .collect();
        assert_eq!(unbreakable, ["bedrock"]);
    }

    #[test]
    fn block_state_keeps_variants_and_rejects_non_blocks() {
        use crate::stack::ItemStack;

        let granite = block_state(ItemId::STONE, 1).expect("granite");
        assert_eq!(
            granite,
            BlockState {
                block: ItemId::STONE,
                meta: 1
            }
        );
        assert_eq!(granite.raw(), (1 << 4) | 1);
        assert_eq!(
            BlockState::from_stack(ItemStack::with_meta(ItemId::STONE, 1, 1)),
            Some(granite)
        );

        for (item, meta) in [
            (ItemId::STONE, 6),
            (ItemId::PLANKS, 5),
            (ItemId::SAPLING, 5),
            (ItemId::LOG, 3),
            (ItemId::LEAVES, 3),
            (ItemId::SLAB, 15),
            (ItemId::STAIRS, 15),
        ] {
            assert!(block_state(item, meta).is_some(), "{item} meta {meta}");
        }
        for (item, meta) in [
            (ItemId::STONE, 7),
            (ItemId::PLANKS, 6),
            (ItemId::SAPLING, 6),
            (ItemId::LOG, 4),
            (ItemId::LEAVES, 4),
            (ItemId::SLAB, 16),
        ] {
            assert!(block_state(item, meta).is_none(), "{item} meta {meta}");
        }

        assert_eq!(block_state(ItemId::LOG, 2).unwrap().meta, 2);
        assert_eq!(block_state(ItemId::STAIRS, 3).unwrap().meta, 3);
        assert_eq!(block_state(ItemId::APPLE, 0), None);
        assert_eq!(block_state(ItemId::STICK, 0), None);
        assert_eq!(block_state(ItemId::IRON_PICKAXE, 0), None);
        assert_eq!(block_state(ItemId::new(999), 0), None);
        assert_eq!(
            BlockState::from_stack(ItemStack::with_meta(ItemId::STONE, 1, 7)),
            None
        );
    }

    #[test]
    fn blocks_that_require_a_tool_name_one() {
        for facts in BLOCKS.iter().filter(|b| b.requires_tool) {
            assert!(
                facts.tool.is_some(),
                "{} needs a tool but has none",
                facts.name
            );
        }
    }

    #[test]
    fn accepts_tool_respects_kind_and_tier() {
        let iron_ore = block(ItemId::IRON_ORE).expect("iron ore");
        assert!(iron_ore.accepts_tool(ToolKind::Pickaxe, ToolTier::Stone));
        assert!(iron_ore.accepts_tool(ToolKind::Pickaxe, ToolTier::Diamond));
        assert!(!iron_ore.accepts_tool(ToolKind::Pickaxe, ToolTier::Wood));
        assert!(!iron_ore.accepts_tool(ToolKind::Axe, ToolTier::Diamond));

        let obsidian = block(ItemId::OBSIDIAN).expect("obsidian");
        assert!(obsidian.accepts_tool(ToolKind::Pickaxe, ToolTier::Diamond));
        assert!(!obsidian.accepts_tool(ToolKind::Pickaxe, ToolTier::Iron));
    }
}
