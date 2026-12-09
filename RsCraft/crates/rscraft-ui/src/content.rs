//! Data-driven creative tabs and item lists.
//!
//! Every entry is an id that exists in today's `rscraft-items`; adding a tab or
//! an item needs no screen code. Block ids render as isometric icons, item ids
//! as 2D sprites.

use rscraft_items::block::block;
use rscraft_items::item::{ItemId, item};

/// A creative tab. `items` is what the grid shows; empty tabs are still drawn
/// and clickable so later tables can fill them.
#[derive(Clone, Copy, Debug)]
pub struct CreativeTab {
    pub title: &'static str,
    /// Item used for the 16x16 tab icon.
    pub icon: ItemId,
    pub items: &'static [ItemId],
}

const BUILDING: &[ItemId] = &[
    ItemId::STONE,
    ItemId::GRASS,
    ItemId::DIRT,
    ItemId::COBBLESTONE,
    ItemId::PLANKS,
    ItemId::SAND,
    ItemId::GRAVEL,
    ItemId::LOG,
    ItemId::LEAVES,
    ItemId::GLASS,
    ItemId::IRON_BLOCK,
    ItemId::SLAB,
    ItemId::BRICKS,
    ItemId::STAIRS,
    ItemId::OBSIDIAN,
    ItemId::DIAMOND_ORE,
    ItemId::FURNACE,
    ItemId::BOOKSHELF,
    ItemId::CRAFTING_TABLE,
    ItemId::CHEST,
    ItemId::COAL_ORE,
    ItemId::IRON_ORE,
    ItemId::BEDROCK,
];

const DECORATION: &[ItemId] = &[
    ItemId::SAPLING,
    ItemId::TORCH,
    ItemId::LEAVES,
    ItemId::GLASS,
    ItemId::CHEST,
];

const FOOD: &[ItemId] = &[ItemId::APPLE, ItemId::BREAD, ItemId::WHEAT];

const TOOLS: &[ItemId] = &[
    ItemId::WOOD_PICKAXE,
    ItemId::STONE_PICKAXE,
    ItemId::IRON_PICKAXE,
    ItemId::DIAMOND_PICKAXE,
    ItemId::IRON_SHOVEL,
    ItemId::IRON_AXE,
    ItemId::FLINT_AND_STEEL,
];

const COMBAT: &[ItemId] = &[
    ItemId::WOOD_SWORD,
    ItemId::IRON_SWORD,
    ItemId::DIAMOND_SWORD,
    ItemId::LEATHER_HELMET,
    ItemId::LEATHER_CHESTPLATE,
    ItemId::DIAMOND_CHESTPLATE,
];

const MATERIALS: &[ItemId] = &[
    ItemId::STICK,
    ItemId::COAL,
    ItemId::IRON_INGOT,
    ItemId::DIAMOND,
    ItemId::FLINT,
    ItemId::BRICK,
    ItemId::PAPER,
    ItemId::BOOK,
    ItemId::LEATHER,
];

const MISCELLANEOUS: &[ItemId] = &[
    ItemId::COAL,
    ItemId::IRON_INGOT,
    ItemId::DIAMOND,
    ItemId::FLINT,
    ItemId::BRICK,
    ItemId::PAPER,
    ItemId::BOOK,
    ItemId::LEATHER,
];

/// 1.8's first-row tabs, then second-row tabs. The last slot of each row is
/// the wide search / saved-hotbar tab in the reference.
pub static TABS: &[CreativeTab] = &[
    CreativeTab {
        title: "Building Blocks",
        icon: ItemId::GRASS,
        items: BUILDING,
    },
    CreativeTab {
        title: "Decoration Blocks",
        icon: ItemId::SAPLING,
        items: DECORATION,
    },
    CreativeTab {
        title: "Redstone",
        icon: ItemId::TORCH,
        items: &[],
    },
    CreativeTab {
        title: "Transportation",
        icon: ItemId::CHEST,
        items: &[],
    },
    CreativeTab {
        title: "Miscellaneous",
        icon: ItemId::COAL,
        items: MISCELLANEOUS,
    },
    CreativeTab {
        title: "Food",
        icon: ItemId::APPLE,
        items: FOOD,
    },
    CreativeTab {
        title: "Tools",
        icon: ItemId::IRON_PICKAXE,
        items: TOOLS,
    },
    CreativeTab {
        title: "Combat",
        icon: ItemId::IRON_SWORD,
        items: COMBAT,
    },
    CreativeTab {
        title: "Brewing",
        icon: ItemId::GLASS,
        items: &[],
    },
    CreativeTab {
        title: "Materials",
        icon: ItemId::IRON_INGOT,
        items: MATERIALS,
    },
];

/// Model file (under `models/block/`) for a block item, or `None` when the
/// item is a flat sprite (sapling, torch, …).
pub fn block_model(item: ItemId) -> Option<&'static str> {
    Some(match item {
        ItemId::STONE => "stone",
        ItemId::GRASS => "grass_normal",
        ItemId::DIRT => "dirt",
        ItemId::COBBLESTONE => "cobblestone",
        ItemId::PLANKS => "oak_planks",
        ItemId::BEDROCK => "bedrock",
        ItemId::SAND => "sand",
        ItemId::GRAVEL => "gravel",
        ItemId::IRON_ORE => "iron_ore",
        ItemId::COAL_ORE => "coal_ore",
        ItemId::LOG => "oak_log",
        ItemId::LEAVES => "oak_leaves",
        ItemId::GLASS => "glass",
        ItemId::IRON_BLOCK => "iron_block",
        ItemId::SLAB => "half_slab_stone",
        ItemId::BRICKS => "brick",
        ItemId::STAIRS => "oak_stairs",
        ItemId::OBSIDIAN => "obsidian",
        ItemId::DIAMOND_ORE => "diamond_ore",
        ItemId::FURNACE => "furnace",
        ItemId::BOOKSHELF => "bookshelf",
        ItemId::CRAFTING_TABLE => "crafting_table",
        _ => return None,
    })
}

/// Flat sprite path (under `textures/`) for an item, falling back to blocks.
pub fn sprite_path(stack: ItemId) -> Option<String> {
    let name = rscraft_items::name(stack);
    let candidates = [format!("items/{name}.png"), format!("blocks/{name}.png")];
    if block(stack).is_some() {
        let block_name = match stack {
            ItemId::PLANKS => "planks_oak",
            ItemId::LOG => "log_oak",
            ItemId::LEAVES => "leaves_oak",
            ItemId::SLAB => "stone_slab_top",
            ItemId::STAIRS => "planks_oak",
            ItemId::SAPLING => "sapling_oak",
            ItemId::TORCH => "torch_on",
            ItemId::CHEST => "planks_oak",
            _ => name,
        };
        return Some(format!("blocks/{block_name}.png"));
    }
    for candidate in candidates {
        if candidate.starts_with("items/") {
            return Some(candidate);
        }
    }
    item(stack).map(|_| format!("items/{name}.png"))
}

/// A small sample survival inventory, using only items the crate defines.
pub fn sample_inventory() -> rscraft_items::inventory::Inventory {
    use rscraft_items::stack::ItemStack;
    let mut inv = rscraft_items::inventory::Inventory::new();
    inv.select(8);
    inv.set(8, Some(ItemStack::new(ItemId::PLANKS, 12)));
    inv.set(0, Some(ItemStack::new(ItemId::IRON_PICKAXE, 1)));
    inv.set(1, Some(ItemStack::new(ItemId::IRON_SWORD, 1)));
    inv.set(2, Some(ItemStack::new(ItemId::BREAD, 4)));
    inv.set(3, Some(ItemStack::new(ItemId::STICK, 24)));
    inv.set(4, Some(ItemStack::new(ItemId::COAL, 16)));
    inv.set_armor(
        rscraft_items::item::ArmorSlot::Chestplate,
        Some(ItemStack::new(ItemId::LEATHER_CHESTPLATE, 1)),
    );
    inv
}

/// A readable item name for the HUD and tooltips.
pub fn display_name(id: ItemId) -> String {
    match id {
        ItemId::PLANKS => "Oak Wood Planks".into(),
        ItemId::LOG => "Oak Wood".into(),
        ItemId::LEAVES => "Oak Leaves".into(),
        ItemId::SLAB => "Stone Slab".into(),
        ItemId::STAIRS => "Oak Wood Stairs".into(),
        ItemId::SAPLING => "Oak Sapling".into(),
        ItemId::BEDROCK => "Bedrock".into(),
        ItemId::COBBLESTONE => "Cobblestone".into(),
        ItemId::CRAFTING_TABLE => "Crafting Table".into(),
        ItemId::IRON_ORE => "Iron Ore".into(),
        ItemId::COAL_ORE => "Coal Ore".into(),
        ItemId::DIAMOND_ORE => "Diamond Ore".into(),
        ItemId::IRON_BLOCK => "Block of Iron".into(),
        ItemId::IRON_PICKAXE => "Iron Pickaxe".into(),
        ItemId::IRON_SWORD => "Iron Sword".into(),
        ItemId::IRON_SHOVEL => "Iron Shovel".into(),
        ItemId::IRON_AXE => "Iron Axe".into(),
        ItemId::WOOD_PICKAXE => "Wooden Pickaxe".into(),
        ItemId::WOOD_SWORD => "Wooden Sword".into(),
        ItemId::STONE_PICKAXE => "Stone Pickaxe".into(),
        ItemId::DIAMOND_PICKAXE => "Diamond Pickaxe".into(),
        ItemId::DIAMOND_SWORD => "Diamond Sword".into(),
        ItemId::LEATHER_HELMET => "Leather Cap".into(),
        ItemId::LEATHER_CHESTPLATE => "Leather Tunic".into(),
        ItemId::DIAMOND_CHESTPLATE => "Diamond Chestplate".into(),
        ItemId::FLINT_AND_STEEL => "Flint and Steel".into(),
        _ => {
            let mut out = String::new();
            for (index, word) in rscraft_items::name(id).split('_').enumerate() {
                if index > 0 {
                    out.push(' ');
                }
                let mut chars = word.chars();
                if let Some(first) = chars.next() {
                    out.extend(first.to_uppercase());
                    out.extend(chars);
                }
            }
            out
        }
    }
}
