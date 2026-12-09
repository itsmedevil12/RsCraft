//! RsCraft's 1.8.9 item and block data.
//!
//! This crate is the hand-written half of the data layer described in
//! `RSCRAFT_AUDIT.md` (phase 0, option *b*): numeric 1.8.9 ids, block hardness
//! and harvest rules, tool tiers, the mining-time formula, a player inventory
//! with **36 main slots + 4 armour slots and no offhand**, and the shaped and
//! shapeless recipes the first survival milestone needs.
//!
//! It has no dependencies, no rendering and no networking. It knows nothing
//! about chunks or entities; [`ItemId`] uses the same numbers as
//! `rscraft_world::block`, so the two can be reconciled without a lookup table.
//!
//! # What this is, and is not
//!
//! * Ids are the 1.8.9 numeric ids, where blocks occupy `0..=255` and items
//!   `256..`. A block's item form reuses the block id (as 1.8 does for every
//!   block in this table), so [`ItemId::LOG`] is both the block and its stack.
//! * [`ItemStack`] carries `count` and `damage`; there is no NBT. The damage
//!   field doubles as the pre-flattening metadata value, exactly as 1.8's
//!   `ItemStack` does, and as durability for tools and armour.
//! * Mining is the 1.8 `getPlayerRelativeBlockHardness` formula with a
//!   `canHarvestBlock` check. Enchantments, potions, water and airborne
//!   penalties are not modelled; see [`mining`]. Tool wear (1 point per broken
//!   non-zero-hardness block) is [`wear_on_break`].
//! * Crafting is `ShapedRecipes` (which, in 1.8, always also accepts the
//!   mirror image) and `ShapelessRecipes`, matched against a 3×3 grid.
//! * Block drops are the unenchanted 1.8.9 tables; [`drops`] notes where
//!   Fortune, Silk Touch, shears or metadata variants are not modelled.
//! * Smelting is the complete `FurnaceRecipes` table, fuel burn times are
//!   [`fuel`], food values are [`food`] and armour defence is [`armor`].
//! * [`data`] adds the **whole** 1.8.9 registry (198 blocks, 337 items) plus 933
//!   crafting recipes generated from a Java probe of the jar and checked
//!   against PrismarineJS minecraft-data. The curated tables above stay first
//!   in every lookup, so their values are unchanged.
//! * The furnace's inventory/tick loop, hunger drain and enchantments are out
//!   of scope.
//!
//! # Uncertain values
//!
//! Every entry carries a [`Certainty`]. When a value was inferred rather than
//! read from 1.8.9's own tables it is marked [`Certainty::Uncertain`] with the
//! reason, and [`uncertain`] lists them all. The test suite asserts that every
//! uncertain entry has a non-empty reason.
#![forbid(unsafe_code)]

pub mod armor;
pub mod block;
pub mod crafting;
pub mod data;
pub mod drops;
pub mod food;
pub mod fuel;
mod generated;
mod generated_icons;
pub mod icons;
pub mod inventory;
pub mod item;
pub mod mining;
pub mod smelting;
pub mod stack;

pub use armor::{ArmorEntry, armor, armors, defense_points};
pub use block::{BlockFacts, BlockState, block, block_state, blocks};
pub use crafting::{
    CraftingGrid, Ingredient, Recipe, ShapedRecipe, ShapelessRecipe, craft, craft_and_consume,
    craft_and_consume_within, craft_within, find_within, recipes,
};
pub use data::{
    BlockEntry, ItemEntry, TableRecipe, all_blocks, all_items, block_by_name, block_entry,
    item_by_name, item_entry, table_recipes,
};
pub use drops::{DropGroup, DropMeta, DropTable, WeightedDrop, block_drops, roll_drops};
pub use food::{FoodEntry, food, foods, saturation_restored};
pub use fuel::{FuelEntry, fuel_ticks, fuels, is_fuel};
pub use icons::{FaceTint, Icon, IconEntry, IconLayer, IconSpec, Tint, first_icon, icon, icons};
pub use inventory::{ARMOR_SLOTS, HOTBAR_SLOTS, Inventory, MAIN_SLOTS, TOTAL_SLOTS};
pub use item::{ArmorSlot, ItemDef, ItemId, Tool, ToolKind, ToolTier, item, items};
pub use mining::{break_seconds, break_ticks, can_harvest, wear_on_break};
pub use smelting::{SmeltingRecipe, smelt, smelting, smelting_recipes};
pub use stack::ItemStack;

/// How much a value can be trusted.
///
/// Most of this table is taken from 1.8.9's hardcoded `Block`/`Item`/tool
/// constructors. A few fields are inferred from the block material or from
/// behaviour rather than read directly; those carry a reason so a reader can
/// decide whether to verify them against a jar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Certainty {
    /// Read from (or a direct consequence of) 1.8.9's own values.
    Certain,
    /// Best known value, but not confirmed against a 1.8.9 jar.
    Uncertain(&'static str),
}

impl Certainty {
    pub const fn is_uncertain(self) -> bool {
        matches!(self, Self::Uncertain(_))
    }

    /// The reason this value is uncertain, if it is.
    pub const fn reason(self) -> Option<&'static str> {
        match self {
            Self::Certain => None,
            Self::Uncertain(reason) => Some(reason),
        }
    }
}

/// The name of any 1.8.9 id, block or item.
pub fn name(id: ItemId) -> &'static str {
    if let Some(def) = item(id) {
        def.name
    } else if let Some(facts) = block(id) {
        facts.name
    } else {
        "unknown"
    }
}

/// Every entry, block or item, whose value is flagged uncertain.
///
/// Yields `(name, reason)`. Empty reasons are a bug and are rejected by a test.
pub fn uncertain() -> impl Iterator<Item = (&'static str, &'static str)> {
    let blocks = blocks()
        .iter()
        .filter_map(|b| b.certainty.reason().map(|reason| (b.name, reason)));
    let items = items()
        .iter()
        .filter_map(|i| i.certainty.reason().map(|reason| (i.name, reason)));
    let full_blocks = data::BLOCK_TABLE
        .iter()
        .filter_map(|b| b.certainty.reason().map(|reason| (b.name, reason)));
    let full_items = data::ITEM_TABLE
        .iter()
        .filter_map(|i| i.certainty.reason().map(|reason| (i.name, reason)));
    let foods = food::FOOD_TABLE
        .iter()
        .filter_map(|f| f.certainty.reason().map(|reason| ("food", reason)));
    let drops = drops::uncertain();
    let smelting = smelting::uncertain();
    blocks
        .chain(items)
        .chain(full_blocks)
        .chain(full_items)
        .chain(foods)
        .chain(drops)
        .chain(smelting)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_uncertain_value_says_why() {
        for (name, reason) in uncertain() {
            assert!(
                !reason.trim().is_empty(),
                "{name} is marked uncertain without a reason"
            );
        }
    }

    #[test]
    fn names_cover_blocks_and_items() {
        assert_eq!(name(ItemId::STONE), "stone");
        assert_eq!(name(ItemId::DIAMOND_PICKAXE), "diamond_pickaxe");
        assert_eq!(name(ItemId::new(999)), "unknown");
    }
}
