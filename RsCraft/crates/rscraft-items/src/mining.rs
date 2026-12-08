//! 1.8.9 break times.
//!
//! The formula is `Block.getPlayerRelativeBlockHardness` plus
//! `EntityPlayer.getToolDigEfficiency`:
//!
//! ```text
//! divisor  = canHarvest ? 30 : 100
//! per_tick = toolSpeed / hardness / divisor
//! ticks    = ceil(1 / per_tick)
//! ```
//!
//! The speed is the tool tier's `getEfficiencyOnProperMaterial` when the tool
//! class matches the block's material, otherwise `1.0`. Ticks are at 20 TPS,
//! so `seconds = ticks / 20`.
//!
//! Not modelled (none of it is in this milestone): Efficiency, Haste/Mining
//! Fatigue, the 5× penalties for being underwater without Aqua Affinity or for
//! being airborne, the sword's 1.5× on plants/vines and 15× on cobweb, and
//! shears. A bare hand or a mismatched tool always gets speed 1.
//!
//! The tick count is the first tick on which accumulated damage reaches 1.0,
//! i.e. `ceil`. The epsilon subtraction keeps exact values such as
//! `0.8 × 30 / 2 = 12` from rounding up to 13 in floating point.

use crate::block::{BlockFacts, block};
use crate::item::{ItemId, ToolKind, item, tool};
use crate::stack::ItemStack;

/// 1.8 `canHarvestBlock` / `InventoryPlayer.canHeldItemHarvest`.
///
/// Blocks whose material is tool-not-required (dirt, sand, wood, glass, …)
/// always return `true`; everything else needs a tool of the block's class at
/// or above its harvest level. This captures vanilla's per-item
/// `canHarvestBlock` overrides for the five tool classes; it does not model
/// shears or a sword's cobweb exception.
pub fn can_harvest(block: &BlockFacts, held: Option<&ItemStack>) -> bool {
    if !block.requires_tool {
        return true;
    }
    let Some(held_tool) = held.and_then(|stack| tool(stack.item())) else {
        return false;
    };
    block.tool == Some(held_tool.kind) && held_tool.tier.level() >= block.harvest_level
}

/// The speed multiplier a held stack contributes to this block.
pub fn dig_speed(block: &BlockFacts, held: Option<&ItemStack>) -> f32 {
    match held.and_then(|stack| tool(stack.item())) {
        Some(held_tool) if block.tool == Some(held_tool.kind) => held_tool.tier.speed(),
        _ => 1.0,
    }
}

/// Ticks to break a block with the held stack, or `None` if it can never be
/// broken (bedrock).
///
/// A hardness of `0.0` returns `Some(0)`: the break is immediate.
pub fn break_ticks_for(block: &BlockFacts, held: Option<&ItemStack>) -> Option<u32> {
    if block.hardness < 0.0 {
        return None;
    }
    if block.hardness == 0.0 {
        return Some(0);
    }
    let divisor = if can_harvest(block, held) {
        30.0
    } else {
        100.0
    };
    let per_tick = f64::from(dig_speed(block, held)) / f64::from(block.hardness) / divisor;
    let ticks = (1.0 / per_tick - 1e-6).ceil();
    Some(ticks.max(0.0) as u32)
}

/// Ticks to break the block with this id, or `None` if there is no such block
/// or it is unbreakable.
pub fn break_ticks(block_id: ItemId, held: Option<&ItemStack>) -> Option<u32> {
    block(block_id).and_then(|facts| break_ticks_for(facts, held))
}

/// `break_ticks` as seconds at 20 TPS.
pub fn break_seconds(block_id: ItemId, held: Option<&ItemStack>) -> Option<f32> {
    break_ticks(block_id, held).map(|ticks| ticks as f32 / 20.0)
}

/// Whether the item id is a tool that matches some block, for callers that
/// want to validate a held stack before mining.
pub fn is_tool(item_id: ItemId) -> bool {
    item(item_id).is_some_and(|def| def.is_tool())
}

/// Apply the durability wear 1.8.9 charges for destroying `block`, returning
/// `true` if the held stack broke.
///
/// `ItemTool.func_179218_a` (the shared implementation for pickaxes, axes and
/// shovels) damages the stack by 1 whenever the block's hardness is not `0.0`,
/// regardless of whether the tool is the right class for the block. Swords use
/// `ItemSword.func_179218_a`, which only damages on cobweb (id 30, not in this
/// table); hoes do not wear from breaking blocks in 1.8.9. Creative mode,
/// Unbreaking and the tool's own `getIsTool` requirements are not modelled.
pub fn wear_on_break(held: &mut ItemStack, block: &BlockFacts) -> bool {
    let Some(held_tool) = tool(held.item()) else {
        return false;
    };
    let wears = match held_tool.kind {
        ToolKind::Pickaxe | ToolKind::Axe | ToolKind::Shovel => block.hardness != 0.0,
        ToolKind::Sword => block.id == ItemId::new(30),
        ToolKind::Hoe => false,
    };
    wears && held.damage_item(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::{ItemId, ToolKind, ToolTier};

    fn held(id: ItemId) -> ItemStack {
        ItemStack::new(id, 1)
    }

    fn ticks(block_id: ItemId, held: Option<&ItemStack>) -> u32 {
        break_ticks(block_id, held).expect("block should be breakable")
    }

    #[test]
    fn stone_times_match_the_1_8_9_tables() {
        let wood = held(ItemId::WOOD_PICKAXE);
        let stone = held(ItemId::STONE_PICKAXE);
        let iron = held(ItemId::IRON_PICKAXE);
        let diamond = held(ItemId::DIAMOND_PICKAXE);

        // 1.15 s, 0.60 s, 0.40 s, 0.30 s.
        assert_eq!(ticks(ItemId::STONE, Some(&wood)), 23);
        assert_eq!(ticks(ItemId::STONE, Some(&stone)), 12);
        assert_eq!(ticks(ItemId::STONE, Some(&iron)), 8);
        assert_eq!(ticks(ItemId::STONE, Some(&diamond)), 6);

        // By hand: 7.5 s, and it does not drop.
        assert_eq!(ticks(ItemId::STONE, None), 150);
        assert!(!can_harvest(block(ItemId::STONE).unwrap(), None));
    }

    #[test]
    fn diamond_is_faster_than_iron_and_slower_than_gold() {
        assert_eq!(ToolTier::Gold.speed(), 12.0);
        assert_eq!(ToolTier::Diamond.speed(), 8.0);
        let diamond_pick = held(ItemId::DIAMOND_PICKAXE);
        let iron_pick = held(ItemId::IRON_PICKAXE);
        assert!(ticks(ItemId::STONE, Some(&diamond_pick)) < ticks(ItemId::STONE, Some(&iron_pick)));
    }

    #[test]
    fn dirt_and_sand_are_harvestable_by_hand() {
        assert!(can_harvest(block(ItemId::DIRT).unwrap(), None));
        // 0.5 × 30 / 1 = 15 ticks = 0.75 s.
        assert_eq!(ticks(ItemId::DIRT, None), 15);
        assert_eq!(ticks(ItemId::SAND, None), 15);
        // 0.5 × 30 / 6 = 2.5 → 3 ticks with an iron shovel.
        let shovel = held(ItemId::IRON_SHOVEL);
        assert_eq!(ticks(ItemId::DIRT, Some(&shovel)), 3);
    }

    #[test]
    fn ore_times_and_tiers_match_1_8_9() {
        let wood = held(ItemId::WOOD_PICKAXE);
        let stone = held(ItemId::STONE_PICKAXE);
        let iron = held(ItemId::IRON_PICKAXE);
        let diamond = held(ItemId::DIAMOND_PICKAXE);

        // Coal ore is harvestable with a wooden pickaxe: 2.25 s.
        assert_eq!(ticks(ItemId::COAL_ORE, Some(&wood)), 45);
        // Iron ore needs stone: wooden picks accumulate damage but get no drop.
        assert!(!can_harvest(block(ItemId::IRON_ORE).unwrap(), Some(&wood)));
        assert!(can_harvest(block(ItemId::IRON_ORE).unwrap(), Some(&stone)));
        // Diamond ore needs iron: 15 ticks with iron, 12 with diamond.
        assert!(!can_harvest(
            block(ItemId::DIAMOND_ORE).unwrap(),
            Some(&stone)
        ));
        assert_eq!(ticks(ItemId::DIAMOND_ORE, Some(&iron)), 15);
        assert_eq!(ticks(ItemId::DIAMOND_ORE, Some(&diamond)), 12);
    }

    #[test]
    fn obsidian_needs_diamond_and_takes_9_4_seconds() {
        let iron = held(ItemId::IRON_PICKAXE);
        let diamond = held(ItemId::DIAMOND_PICKAXE);
        assert!(!can_harvest(block(ItemId::OBSIDIAN).unwrap(), Some(&iron)));
        assert!(can_harvest(
            block(ItemId::OBSIDIAN).unwrap(),
            Some(&diamond)
        ));
        // 50 × 30 / 8 = 187.5 → 188 ticks.
        assert_eq!(ticks(ItemId::OBSIDIAN, Some(&diamond)), 188);
        // Wrong tier: 50 × 100 / 6 = 833.3 → 834 ticks.
        assert_eq!(ticks(ItemId::OBSIDIAN, Some(&iron)), 834);
    }

    #[test]
    fn bedrock_never_breaks_and_hardness_zero_is_instant() {
        assert_eq!(break_ticks(ItemId::BEDROCK, None), None);
        assert_eq!(
            break_ticks(ItemId::BEDROCK, Some(&held(ItemId::DIAMOND_PICKAXE))),
            None
        );
        assert_eq!(break_ticks(ItemId::TORCH, None), Some(0));
        assert_eq!(break_seconds(ItemId::TORCH, None), Some(0.0));
    }

    #[test]
    fn a_mismatched_tool_gets_no_speed_bonus() {
        let axe = held(ItemId::IRON_AXE);
        assert_eq!(dig_speed(block(ItemId::STONE).unwrap(), Some(&axe)), 1.0);
        assert!(!can_harvest(block(ItemId::STONE).unwrap(), Some(&axe)));
        assert_eq!(ticks(ItemId::STONE, Some(&axe)), 150);
    }

    #[test]
    fn wood_blocks_can_be_harvested_by_hand_but_an_axe_is_faster() {
        let planks = block(ItemId::PLANKS).unwrap();
        assert!(can_harvest(planks, None));
        // 2.0 × 30 / 1 = 60 ticks by hand, 2.0 × 30 / 6 = 10 with an iron axe.
        assert_eq!(ticks(ItemId::PLANKS, None), 60);
        assert_eq!(ticks(ItemId::PLANKS, Some(&held(ItemId::IRON_AXE))), 10);
        assert_eq!(dig_speed(planks, Some(&held(ItemId::IRON_AXE))), 6.0);
    }

    #[test]
    fn seconds_are_ticks_over_twenty() {
        let diamond = held(ItemId::DIAMOND_PICKAXE);
        let seconds = break_seconds(ItemId::OBSIDIAN, Some(&diamond)).unwrap();
        assert!((seconds - 9.4).abs() < 1e-6);
    }

    #[test]
    fn tool_and_kind_helpers() {
        assert!(is_tool(ItemId::IRON_PICKAXE));
        assert!(!is_tool(ItemId::STICK));
        assert_eq!(
            crate::item::tool(ItemId::IRON_AXE),
            Some(crate::item::Tool {
                kind: ToolKind::Axe,
                tier: ToolTier::Iron
            })
        );
    }

    #[test]
    fn tools_wear_one_point_per_destroyed_block() {
        let stone = block(ItemId::STONE).unwrap();
        let mut pick = held(ItemId::IRON_PICKAXE);
        assert!(!wear_on_break(&mut pick, stone));
        assert_eq!(pick.damage(), 1);

        // ItemTool charges any pickaxe/axe/shovel, even the wrong class.
        let mut axe = held(ItemId::IRON_AXE);
        assert!(!wear_on_break(&mut axe, stone));
        assert_eq!(axe.damage(), 1);

        let dirt = block(ItemId::DIRT).unwrap();
        let mut shovel = held(ItemId::IRON_SHOVEL);
        assert!(!wear_on_break(&mut shovel, dirt));
        assert_eq!(shovel.damage(), 1);
    }

    #[test]
    fn zero_hardness_blocks_cost_no_durability() {
        let mut pick = held(ItemId::IRON_PICKAXE);
        assert!(!wear_on_break(&mut pick, block(ItemId::TORCH).unwrap()));
        assert_eq!(pick.damage(), 0);
        assert!(!wear_on_break(&mut pick, block(ItemId::SAPLING).unwrap()));
        assert_eq!(pick.damage(), 0);
    }

    #[test]
    fn swords_and_hands_do_not_wear_on_ordinary_blocks() {
        let stone = block(ItemId::STONE).unwrap();
        let mut sword = held(ItemId::IRON_SWORD);
        assert!(!wear_on_break(&mut sword, stone));
        assert_eq!(sword.damage(), 0);

        let mut stick = held(ItemId::STICK);
        assert!(!wear_on_break(&mut stick, stone));
        assert_eq!(stick.damage(), 0);
    }

    #[test]
    fn the_wear_that_passes_max_damage_breaks_the_tool() {
        let stone = block(ItemId::STONE).unwrap();
        let mut pick = ItemStack::with_meta(ItemId::IRON_PICKAXE, 1, 250);
        assert!(wear_on_break(&mut pick, stone));
        assert!(pick.is_empty());
        assert_eq!(pick.damage(), 0);
    }
}
