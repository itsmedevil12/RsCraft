//! Data-driven creative tabs and item metadata.
//!
//! Tabs and entries come from `rscraft-items`' generated icon table, which is
//! the full 1.8.9 item/subtype list. Nothing here guesses a texture: every
//! visual decision is made by `rscraft_items::icon()`.

use rscraft_items::data::{block_entry, item_entry};
use rscraft_items::icons::IconSpec;
use rscraft_items::item::{ItemId, ToolKind};
use rscraft_items::stack::ItemStack;
use std::sync::OnceLock;

/// One creative entry: an item and its metadata value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub item: ItemId,
    pub damage: u16,
}

impl Entry {
    pub fn stack(self, count: u8) -> ItemStack {
        ItemStack::with_meta(self.item, count, self.damage)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabKind {
    Building,
    Decoration,
    Redstone,
    Transportation,
    Miscellaneous,
    Food,
    Tools,
    Combat,
    Brewing,
    Materials,
}

#[derive(Clone, Copy, Debug)]
pub struct CreativeTab {
    pub title: &'static str,
    pub kind: TabKind,
}

/// 1.8's tab order: five per row, no guessed search/saved tabs.
pub static TABS: &[CreativeTab] = &[
    CreativeTab {
        title: "Building Blocks",
        kind: TabKind::Building,
    },
    CreativeTab {
        title: "Decoration Blocks",
        kind: TabKind::Decoration,
    },
    CreativeTab {
        title: "Redstone",
        kind: TabKind::Redstone,
    },
    CreativeTab {
        title: "Transportation",
        kind: TabKind::Transportation,
    },
    CreativeTab {
        title: "Miscellaneous",
        kind: TabKind::Miscellaneous,
    },
    CreativeTab {
        title: "Food",
        kind: TabKind::Food,
    },
    CreativeTab {
        title: "Tools",
        kind: TabKind::Tools,
    },
    CreativeTab {
        title: "Combat",
        kind: TabKind::Combat,
    },
    CreativeTab {
        title: "Brewing",
        kind: TabKind::Brewing,
    },
    CreativeTab {
        title: "Materials",
        kind: TabKind::Materials,
    },
];

fn name_has(name: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| name.contains(needle))
}

fn classification(entry: rscraft_items::IconEntry) -> TabKind {
    let id = entry.item;
    let idesc = item_entry(id);
    let block = block_entry(id.get());
    let name = idesc.map_or("", |item| item.name);
    let is_block = block.is_some();

    if block.is_some_and(|block| block.full_cube) {
        return TabKind::Building;
    }
    if rscraft_items::food(id).is_some() {
        return TabKind::Food;
    }
    if name_has(name, &["rail", "minecart", "boat"]) {
        return TabKind::Transportation;
    }
    if name_has(
        name,
        &[
            "redstone",
            "repeater",
            "comparator",
            "piston",
            "dispenser",
            "dropper",
            "hopper",
            "lever",
            "button",
            "pressure_plate",
            "daylight",
            "observer",
            "tripwire",
            "command_block",
            "torch",
        ],
    ) {
        return TabKind::Redstone;
    }
    if idesc.is_some_and(|item| item.armor.is_some()) || name.contains("sword") || name == "bow" {
        return TabKind::Combat;
    }
    if let Some(tool) = idesc.and_then(|item| item.tool) {
        if tool.kind == ToolKind::Sword {
            return TabKind::Combat;
        }
        return TabKind::Tools;
    }
    if name_has(name, &["potion", "glass_bottle", "brewing"]) {
        return TabKind::Brewing;
    }
    if is_block {
        if name_has(name, &["sapling", "flower", "torch", "leaves", "carpet"]) {
            return TabKind::Decoration;
        }
        return TabKind::Miscellaneous;
    }
    if name_has(
        name,
        &[
            "ingot",
            "nugget",
            "gem",
            "diamond",
            "emerald",
            "coal",
            "stick",
            "string",
            "flint",
            "brick",
            "clay",
            "paper",
            "book",
            "leather",
            "feather",
            "bone",
            "gunpowder",
            "dye",
            "wheat",
            "seed",
            "sugar",
            "egg",
            "slime",
            "blaze",
            "ender",
            "ghast",
            "magma",
        ],
    ) {
        return TabKind::Materials;
    }
    TabKind::Miscellaneous
}

fn build_tabs() -> Vec<Vec<Entry>> {
    let mut tabs = vec![Vec::new(); TABS.len()];
    for tab in rscraft_items::icons() {
        let kind = classification(*tab);
        let Some(index) = TABS.iter().position(|candidate| candidate.kind == kind) else {
            continue;
        };
        // Subtypes (planks, wool, potions, …) each have their own icon row.
        tabs[index].push(Entry {
            item: tab.item,
            damage: tab.damage,
        });
    }
    tabs
}

/// The full cached item list for every tab.
pub fn tab_items(index: usize) -> &'static [Entry] {
    static CACHE: OnceLock<Vec<Vec<Entry>>> = OnceLock::new();
    let tabs = CACHE.get_or_init(build_tabs);
    tabs.get(index).map_or(&[], Vec::as_slice)
}

/// The first entry of a tab, used for its tab icon.
pub fn tab_icon(index: usize) -> Entry {
    tab_items(index).first().copied().unwrap_or(Entry {
        item: ItemId::STONE,
        damage: 0,
    })
}

impl Entry {
    /// An unconditional icon lookup, used by tests and the tab strip.
    pub fn icon(self) -> Option<&'static rscraft_items::Icon> {
        rscraft_items::icon(self.item, self.damage)
    }

    pub fn is_block_cube(self) -> bool {
        self.icon()
            .is_some_and(|icon| matches!(icon.spec, IconSpec::BlockCube { .. }))
    }
}

/// The real 1.8.9 display name for an item stack. Metadata variants use the
/// language table's wood/slab/colour names.
pub fn display_name_stack(stack: ItemStack) -> String {
    let id = stack.item();
    let damage = stack.damage();
    let wood = |suffix: &str| {
        const VARIANTS: [&str; 6] = ["Oak", "Spruce", "Birch", "Jungle", "Acacia", "Dark Oak"];
        let index = (damage as usize).min(VARIANTS.len() - 1);
        format!("{} {suffix}", VARIANTS[index])
    };
    match id {
        ItemId::PLANKS => wood("Wood Planks"),
        ItemId::LOG => wood("Wood"),
        ItemId::LEAVES => wood("Leaves"),
        ItemId::SLAB if damage < 8 => {
            const VARIANTS: [&str; 8] = [
                "Stone",
                "Sandstone",
                "Petrified Oak",
                "Cobblestone",
                "Brick",
                "Stone Brick",
                "Nether Brick",
                "Quartz",
            ];
            format!("{} Slab", VARIANTS[damage as usize])
        }
        _ => display_name(id),
    }
}

/// Damage-0 display name from the generated data tables, or a title-cased
/// slug for ids the tables do not cover.
pub fn display_name(id: ItemId) -> String {
    if let Some(item) = item_entry(id) {
        return item.display.to_owned();
    }
    if let Some(block) = block_entry(id.get()) {
        return block.display.to_owned();
    }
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

/// A small sample survival inventory, using only items the crate defines.
pub fn sample_inventory() -> rscraft_items::inventory::Inventory {
    let mut inv = rscraft_items::inventory::Inventory::new();
    // Birch planks (metadata 1) so the HUD spells out the real variant name.
    inv.select(8);
    inv.set(8, Some(ItemStack::with_meta(ItemId::PLANKS, 12, 2)));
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
