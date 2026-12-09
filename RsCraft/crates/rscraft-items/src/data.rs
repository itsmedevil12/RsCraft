//! The full 1.8.9 block and item tables, generated from a Java probe.
//!
//! The hand-written [`crate::blocks`] / [`crate::items`] tables stay as they
//! were: they are the curated subset the first milestones used and are still
//! what [`crate::block`] / [`crate::item`] return first. This module adds the
//! complete registry: every block id `0..=197` and every item id in the 1.8.9
//! `Item` registry, including block item forms.
//!
//! The numbers come from `tools/probe/BlockItemProbe.java`, run against the
//! SRG-remapped 1.8.9 jar. `tools/gen_mc189.py` turns that dump into
//! `generated.rs`. Names and ids are cross-checked against PrismarineJS
//! minecraft-data for 1.8; values minecraft-data does not expose (light
//! opacity, full-cube, harvest level) come from the jar alone.
//!
//! Extending the tables must never change the curated ones: add a line to the
//! generator and regenerate.

use crate::Certainty;
use crate::block::BlockFacts;
use crate::crafting::{CraftingGrid, GRID_SIZE, Ingredient, ShapedRecipe, ShapelessRecipe};
use crate::item::{ArmorSlot, ItemDef, ItemId, Tool, ToolKind};
use crate::stack::ItemStack;

/// One row of the complete block registry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlockEntry {
    pub id: u16,
    /// `minecraft:stone`.
    pub registry: &'static str,
    /// Short slug (`stone`), the same shape as [`crate::BlockFacts::name`].
    pub name: &'static str,
    /// English display name from the jar's language table.
    pub display: &'static str,
    /// The item form's id, if the block has one (water and fire do not).
    pub item: Option<ItemId>,
    pub stack_size: u8,
    pub max_damage: u16,
    /// Largest metadata value any valid state uses.
    pub max_metadata: u8,
    /// Number of valid states (`getValidStates().size()`).
    pub subtypes: u16,
    pub hardness: f32,
    pub resistance: f32,
    pub light: u8,
    /// 1.8 `getLightOpacity`: 0 transparent, 1 for leaves, 255 for opaque.
    pub opacity: u8,
    /// The tool that is faster than the hand, if any.
    pub tool: Option<ToolKind>,
    /// The lowest tier of `tool` that yields a drop; 0 when no tool is needed.
    pub harvest_level: i8,
    /// 1.8's `Material.isToolNotRequired()` inverted: a bare hand breaks it but
    /// gets no drop. Inferred from minecraft-data's `harvestTools`.
    pub requires_tool: bool,
    pub full_cube: bool,
    pub opaque: bool,
    pub material: &'static str,
    pub certainty: Certainty,
}

/// One row of the complete item registry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemEntry {
    pub id: ItemId,
    pub registry: &'static str,
    pub name: &'static str,
    pub display: &'static str,
    pub stack_size: u8,
    pub max_damage: u16,
    /// Largest metadata value with a distinct name/behaviour.
    pub max_metadata: u8,
    pub subtypes: u16,
    pub has_subtypes: bool,
    /// A tool's kind and tier, if this item is one.
    pub tool: Option<Tool>,
    pub armor: Option<ArmorSlot>,
    pub armor_points: u8,
    pub certainty: Certainty,
}

impl BlockEntry {
    /// The same facts in the shape the mining code consumes.
    pub fn facts(self) -> BlockFacts {
        BlockFacts {
            id: self.item.unwrap_or(ItemId::new(self.id)),
            name: self.name,
            hardness: self.hardness,
            tool: self.tool,
            harvest_level: self.harvest_level.max(0) as u8,
            requires_tool: self.requires_tool,
            certainty: self.certainty,
        }
    }
}

impl ItemEntry {
    /// The same row in the curated [`ItemDef`] shape, for containers that only
    /// need stack size, durability, tool and armour slot.
    pub fn def(self) -> ItemDef {
        ItemDef {
            id: self.id,
            name: self.name,
            stack_size: self.stack_size,
            max_damage: self.max_damage,
            tool: self.tool,
            armor: self.armor,
            certainty: self.certainty,
        }
    }
}

/// One generated crafting recipe.
///
/// Unlike [`crate::crafting::Recipe`] it carries the result's metadata, which
/// 1.8 needs for planks, wool, dye and similar. Matching delegates to the same
/// rules as the hand-written recipes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TableRecipe {
    Shaped {
        width: usize,
        height: usize,
        /// Row-major, `width * height`, with `None` for an empty cell.
        pattern: &'static [Option<Ingredient>],
        result: (ItemId, u8),
        result_meta: u16,
    },
    Shapeless {
        ingredients: &'static [Ingredient],
        result: (ItemId, u8),
        result_meta: u16,
    },
}

impl TableRecipe {
    pub fn result(&self) -> ItemStack {
        let (item, count, meta) = match self {
            Self::Shaped {
                result,
                result_meta,
                ..
            } => (result.0, result.1, *result_meta),
            Self::Shapeless {
                result,
                result_meta,
                ..
            } => (result.0, result.1, *result_meta),
        };
        ItemStack::with_meta(item, count, meta)
    }

    pub fn matches(&self, grid: &CraftingGrid) -> bool {
        self.matches_within(grid, GRID_SIZE)
    }

    pub fn matches_within(&self, grid: &CraftingGrid, size: usize) -> bool {
        match self {
            Self::Shaped {
                width,
                height,
                pattern,
                result,
                ..
            } => {
                let shaped = ShapedRecipe {
                    width: *width,
                    height: *height,
                    pattern,
                    result: (result.0, result.1),
                };
                shaped.find_match_within(grid, size).is_some()
            }
            Self::Shapeless { ingredients, .. } => {
                let shapeless = ShapelessRecipe {
                    ingredients,
                    result: (ItemId::AIR, 1),
                };
                shapeless.matched_cells_within(grid, size).is_some()
            }
        }
    }

    /// Consume one item per covered cell of a full 3x3 grid.
    pub fn consume(&self, grid: &mut CraftingGrid) {
        self.consume_within(grid, GRID_SIZE);
    }

    /// Consume one item per covered cell, restricted to a `size x size` grid.
    pub fn consume_within(&self, grid: &mut CraftingGrid, size: usize) {
        match self {
            Self::Shaped {
                width,
                height,
                pattern,
                result,
                ..
            } => {
                let shaped = ShapedRecipe {
                    width: *width,
                    height: *height,
                    pattern,
                    result: (result.0, result.1),
                };
                if let Some(found) = shaped.find_match_within(grid, size) {
                    shaped.consume(grid, found);
                }
            }
            Self::Shapeless {
                ingredients,
                result,
                ..
            } => {
                let shapeless = ShapelessRecipe {
                    ingredients,
                    result: (result.0, result.1),
                };
                if let Some(cells) = shapeless.matched_cells_within(grid, size) {
                    for (row, col) in cells {
                        grid.take_one(row, col);
                    }
                }
            }
        }
    }
}

pub use crate::generated::{
    BLOCK_FACTS_ALL, BLOCK_TABLE, FUEL_TABLE, ITEM_DEFS_ALL, ITEM_TABLE, SMELTING_TABLE,
    TABLE_RECIPE_ENTRIES, TABLE_RECIPES,
};

/// Every block in the 1.8.9 registry.
pub fn all_blocks() -> &'static [BlockEntry] {
    BLOCK_TABLE
}

/// Every non-block item in the 1.8.9 item registry (block items are in
/// [`all_blocks`]).
pub fn all_items() -> &'static [ItemEntry] {
    ITEM_TABLE
}

/// A block by numeric id.
pub fn block_entry(id: u16) -> Option<&'static BlockEntry> {
    BLOCK_TABLE.iter().find(|entry| entry.id == id)
}

/// An item by numeric id.
pub fn item_entry(id: ItemId) -> Option<&'static ItemEntry> {
    ITEM_TABLE.iter().find(|entry| entry.id == id)
}

/// A block by its registry name (`minecraft:stone` or `stone`).
pub fn block_by_name(name: &str) -> Option<&'static BlockEntry> {
    BLOCK_TABLE
        .iter()
        .find(|entry| entry.registry == name || entry.name == name)
}

/// An item by its registry name (`minecraft:apple` or `apple`).
pub fn item_by_name(name: &str) -> Option<&'static ItemEntry> {
    ITEM_TABLE
        .iter()
        .find(|entry| entry.registry == name || entry.name == name)
}

/// Every generated recipe.
pub fn table_recipes() -> &'static [TableRecipe] {
    TABLE_RECIPES
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prismarine_cross_check_ids_hardness_and_durability() {
        for &id in crate::generated::PRISMARINE_BLOCK_IDS {
            assert!(block_entry(id).is_some(), "block {id} missing");
        }
        for &id in crate::generated::PRISMARINE_ITEM_IDS {
            assert!(item_entry(ItemId::new(id)).is_some(), "item {id} missing");
        }
        for &(id, hardness) in crate::generated::PRISMARINE_BLOCK_HARDNESS {
            // The four known minecraft-data mistakes; the jar's value wins.
            if matches!(id, 78 | 99 | 100 | 111) {
                continue;
            }
            let entry = block_entry(id).expect("block from the cross-check");
            assert!(
                (entry.hardness - hardness).abs() < 1e-4,
                "hardness for {}: jar {} vs minecraft-data {hardness}",
                entry.registry,
                entry.hardness
            );
        }
        for &(id, durability) in crate::generated::PRISMARINE_ITEM_DURABILITY {
            let entry = item_entry(ItemId::new(id)).expect("item from the cross-check");
            assert_eq!(
                entry.max_damage, durability,
                "durability for {}",
                entry.registry
            );
        }
    }

    #[test]
    fn the_registry_has_the_1_8_9_size() {
        // 198 blocks (0..=197) and 338 items is what the jar's registries hold.
        assert_eq!(BLOCK_TABLE.len(), 198);
        assert_eq!(ITEM_TABLE.len(), 337);
        assert_eq!(BLOCK_FACTS_ALL.len(), BLOCK_TABLE.len());
    }

    fn probe() -> &'static str {
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tools/data/mc189.tsv"
        ))
    }

    fn probe_rows(section: &str) -> impl Iterator<Item = Vec<&'static str>> {
        let prefix = format!("#{section}\t");
        probe().lines().filter_map(move |line| {
            if !line.starts_with(&prefix) {
                return None;
            }
            let fields: Vec<&'static str> = line.split('\t').collect();
            if matches!(fields.get(1), Some(&"id" | &"index" | &"input_id")) {
                return None;
            }
            Some(fields)
        })
    }

    #[test]
    fn the_tables_match_the_probe_row_for_row() {
        let mut blocks = 0;
        for fields in probe_rows("blocks") {
            let id: u16 = fields[1].parse().expect("block id");
            let entry = block_entry(id).expect("block id from the probe");
            assert_eq!(entry.registry, fields[2], "registry for {id}");
            assert!(
                (entry.hardness - fields[10].parse::<f32>().unwrap()).abs() < 1e-4,
                "hardness for {id}"
            );
            assert!(
                (entry.resistance - fields[11].parse::<f32>().unwrap()).abs() < 1e-4,
                "resistance for {id}"
            );
            assert_eq!(entry.light, fields[12].parse::<u8>().unwrap());
            assert_eq!(entry.opacity, fields[13].parse::<u8>().unwrap());
            assert_eq!(
                entry.stack_size,
                fields[6].parse::<u8>().unwrap(),
                "stack size for {id}"
            );
            assert_eq!(
                entry.max_damage,
                fields[7].parse::<u16>().unwrap(),
                "max damage for {id}"
            );
            assert_eq!(
                entry.max_metadata,
                fields[8].parse::<u8>().unwrap(),
                "metadata for {id}"
            );
            blocks += 1;
        }
        assert_eq!(blocks, BLOCK_TABLE.len());
        assert_eq!(blocks, crate::generated::PROBE_BLOCK_COUNT);

        let mut items = 0;
        for fields in probe_rows("items") {
            let id: ItemId = ItemId::new(fields[1].parse().expect("item id"));
            let entry = item_entry(id).expect("item id from the probe");
            assert_eq!(entry.registry, fields[2], "registry for {id:?}");
            assert_eq!(
                entry.stack_size,
                fields[4].parse::<u8>().unwrap(),
                "stack size for {id:?}"
            );
            assert_eq!(
                entry.max_damage,
                fields[5].parse::<u16>().unwrap(),
                "durability for {id:?}"
            );
            items += 1;
        }
        assert_eq!(items, ITEM_TABLE.len());
        assert_eq!(items, crate::generated::PROBE_ITEM_COUNT);
    }

    #[test]
    fn smelting_fuel_food_and_armour_match_the_probe() {
        let mut smelting = 0;
        for fields in probe_rows("smelting") {
            let input = ItemId::new(fields[1].parse().unwrap());
            let meta: u16 = fields[2].parse().unwrap();
            let output = ItemId::new(fields[3].parse().unwrap());
            let recipe = crate::smelting::smelting(input, meta.min(255) as u8)
                .expect("smelting input from the probe");
            assert_eq!(
                recipe.output_stack(),
                ItemStack::with_meta(
                    output,
                    fields[5].parse().unwrap(),
                    fields[4].parse().unwrap()
                ),
                "smelting {input:?}"
            );
            smelting += 1;
        }
        assert_eq!(smelting, crate::generated::PROBE_SMELTING_COUNT);

        let mut fuel = 0;
        for fields in probe_rows("fuel") {
            let id = ItemId::new(fields[1].parse().unwrap());
            let meta: u8 = fields[2].parse().unwrap();
            assert_eq!(
                crate::fuel::fuel_ticks(id, meta),
                Some(fields[3].parse::<u16>().unwrap()),
                "fuel {id:?}:{meta}"
            );
            fuel += 1;
        }
        assert_eq!(fuel, crate::generated::PROBE_FUEL_COUNT);

        assert_eq!(
            crate::food::food(ItemId::new(260)).map(|f| (f.hunger, f.saturation)),
            Some((4, 0.3))
        );
        assert_eq!(
            crate::armor::armor(ItemId::new(311)).map(|a| (a.defense, a.max_damage)),
            Some((8, 528))
        );
    }

    #[test]
    fn every_generated_recipe_matches_its_own_grid() {
        let mut checked = 0;
        for recipe in TABLE_RECIPES {
            let mut grid = CraftingGrid::new();
            match recipe {
                TableRecipe::Shaped {
                    width,
                    height,
                    pattern,
                    ..
                } => {
                    for (i, cell) in pattern.iter().enumerate() {
                        if let Some(ingredient) = cell {
                            let (row, col) = (i / *width, i % *width);
                            assert!(row < *height && col < *width);
                            grid.set(
                                row,
                                col,
                                Some(ItemStack::with_meta(
                                    ingredient.item,
                                    1,
                                    ingredient.meta.unwrap_or(0).into(),
                                )),
                            );
                        }
                    }
                }
                TableRecipe::Shapeless { ingredients, .. } => {
                    for (i, ingredient) in ingredients.iter().enumerate() {
                        grid.set(
                            i / 3,
                            i % 3,
                            Some(ItemStack::with_meta(
                                ingredient.item,
                                1,
                                ingredient.meta.unwrap_or(0).into(),
                            )),
                        );
                    }
                }
            }
            assert!(recipe.matches(&grid), "{recipe:?} does not match its grid");
            let before = grid.occupied();
            let mut after = grid;
            recipe.consume(&mut after);
            assert_eq!(after.occupied(), 0, "consume left items for {recipe:?}");
            assert!(before > 0);
            checked += 1;
        }
        assert_eq!(checked, TABLE_RECIPES.len());
    }

    #[test]
    fn generated_recipes_are_reachable_through_craft() {
        assert_eq!(
            TABLE_RECIPES.len(),
            crate::generated::TABLE_RECIPE_ENTRIES.len()
        );
        // A dyed wool recipe: white wool plus orange dye makes orange wool
        // (metadata 1). This is one of the rows where minecraft-data omits the
        // result metadata, so the jar's answer is what the table stores.
        let mut grid = CraftingGrid::new();
        grid.set(0, 0, Some(ItemStack::with_meta(ItemId::new(35), 1, 0)));
        grid.set(0, 1, Some(ItemStack::with_meta(ItemId::new(351), 1, 14)));
        assert_eq!(
            crate::craft(&grid),
            Some(ItemStack::with_meta(ItemId::new(35), 1, 1))
        );
    }

    #[test]
    fn ids_are_unique_and_sorted() {
        for pair in BLOCK_TABLE.windows(2) {
            assert!(pair[0].id < pair[1].id, "block ids out of order");
        }
        for pair in ITEM_TABLE.windows(2) {
            assert!(pair[0].id < pair[1].id, "item ids out of order");
        }
    }

    #[test]
    fn names_and_display_names_are_present() {
        for block in BLOCK_TABLE {
            assert!(block.registry.starts_with("minecraft:"));
            assert!(
                !block.display.is_empty(),
                "{} has no display",
                block.registry
            );
            assert!(!block.name.is_empty());
        }
        for item in ITEM_TABLE {
            assert!(item.registry.starts_with("minecraft:"));
            assert!(!item.display.is_empty(), "{} has no display", item.registry);
        }
    }

    #[test]
    fn known_rows_match_the_hand_written_values() {
        let stone = block_entry(1).expect("stone");
        assert_eq!(stone.registry, "minecraft:stone");
        assert_eq!(stone.hardness, 1.5);
        assert_eq!(stone.resistance, 6.0);
        assert!(stone.full_cube);
        assert_eq!(stone.tool, Some(ToolKind::Pickaxe));
        let diamond = item_entry(ItemId::DIAMOND_PICKAXE).expect("diamond pickaxe");
        assert_eq!(diamond.max_damage, 1561);
        assert_eq!(diamond.stack_size, 1);
    }

    #[test]
    fn every_generated_recipe_has_a_known_result() {
        for recipe in TABLE_RECIPES {
            let result = recipe.result();
            assert!(
                crate::name(result.item()) != "unknown",
                "recipe result {:?} is unknown",
                result.item()
            );
        }
    }
}
