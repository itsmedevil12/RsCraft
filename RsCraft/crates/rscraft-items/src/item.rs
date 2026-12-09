//! Numeric item ids, tool tiers and the hand-written item table.
//!
//! 1.8.9 has one numeric id space: block ids `0..=255`, item ids `256..`. A
//! block's item form keeps the block id in every case this table covers, so
//! `planks` is [`ItemId::PLANKS`] whether it is a block in the world or a stack
//! in an inventory. Where 1.8 differs (sugar cane is block 83 but item 338)
//! the block is simply not in this first table.

use crate::Certainty;

/// A 1.8.9 numeric item id.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ItemId(u16);

impl ItemId {
    pub const fn new(id: u16) -> Self {
        Self(id)
    }

    pub const fn get(self) -> u16 {
        self.0
    }

    pub const AIR: Self = Self::new(0);

    // --- block ids (blocks double as their own item form in 1.8) ---------
    pub const STONE: Self = Self::new(1);
    pub const GRASS: Self = Self::new(2);
    pub const DIRT: Self = Self::new(3);
    pub const COBBLESTONE: Self = Self::new(4);
    pub const PLANKS: Self = Self::new(5);
    pub const SAPLING: Self = Self::new(6);
    pub const BEDROCK: Self = Self::new(7);
    pub const SAND: Self = Self::new(12);
    pub const GRAVEL: Self = Self::new(13);
    pub const IRON_ORE: Self = Self::new(15);
    pub const COAL_ORE: Self = Self::new(16);
    pub const LOG: Self = Self::new(17);
    pub const LEAVES: Self = Self::new(18);
    pub const GLASS: Self = Self::new(20);
    pub const IRON_BLOCK: Self = Self::new(42);
    pub const SLAB: Self = Self::new(44);
    pub const BRICKS: Self = Self::new(45);
    pub const BOOKSHELF: Self = Self::new(47);
    pub const OBSIDIAN: Self = Self::new(49);
    pub const TORCH: Self = Self::new(50);
    pub const STAIRS: Self = Self::new(53);
    pub const CHEST: Self = Self::new(54);
    pub const DIAMOND_ORE: Self = Self::new(56);
    pub const CRAFTING_TABLE: Self = Self::new(58);
    pub const FURNACE: Self = Self::new(61);

    // --- item ids --------------------------------------------------------
    pub const IRON_SHOVEL: Self = Self::new(256);
    pub const IRON_PICKAXE: Self = Self::new(257);
    pub const IRON_AXE: Self = Self::new(258);
    pub const FLINT_AND_STEEL: Self = Self::new(259);
    pub const APPLE: Self = Self::new(260);
    pub const COAL: Self = Self::new(263);
    pub const DIAMOND: Self = Self::new(264);
    pub const IRON_INGOT: Self = Self::new(265);
    pub const IRON_SWORD: Self = Self::new(267);
    pub const WOOD_SWORD: Self = Self::new(268);
    pub const WOOD_PICKAXE: Self = Self::new(270);
    pub const STONE_PICKAXE: Self = Self::new(274);
    pub const DIAMOND_SWORD: Self = Self::new(276);
    pub const DIAMOND_PICKAXE: Self = Self::new(278);
    pub const STICK: Self = Self::new(280);
    pub const WHEAT: Self = Self::new(296);
    pub const BREAD: Self = Self::new(297);
    pub const LEATHER_HELMET: Self = Self::new(298);
    pub const LEATHER_CHESTPLATE: Self = Self::new(299);
    pub const IRON_HELMET: Self = Self::new(306);
    pub const DIAMOND_CHESTPLATE: Self = Self::new(311);
    pub const FLINT: Self = Self::new(318);
    pub const LEATHER: Self = Self::new(334);
    pub const BRICK: Self = Self::new(336);
    pub const PAPER: Self = Self::new(339);
    pub const BOOK: Self = Self::new(340);
}

impl std::fmt::Debug for ItemId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}({})", crate::name(*self), self.0)
    }
}

impl std::fmt::Display for ItemId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(crate::name(*self))
    }
}

/// What a tool is for. 1.8 has one class per kind, and speed/can-harvest rules
/// are per class rather than per block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToolKind {
    Pickaxe,
    Axe,
    Shovel,
    Sword,
    Hoe,
}

impl ToolKind {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Pickaxe => "pickaxe",
            Self::Axe => "axe",
            Self::Shovel => "shovel",
            Self::Sword => "sword",
            Self::Hoe => "hoe",
        }
    }
}

/// 1.8.9's five `ToolMaterial` rows.
///
/// `level` is `getHarvestLevel`, `speed` is `getEfficiencyOnProperMaterial`
/// and `uses` is `getMaxUses`. Wood and gold are both harvest level 0; gold is
/// faster but far less durable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToolTier {
    Wood,
    Stone,
    Iron,
    Gold,
    Diamond,
}

impl ToolTier {
    pub const fn level(self) -> u8 {
        match self {
            Self::Wood | Self::Gold => 0,
            Self::Stone => 1,
            Self::Iron => 2,
            Self::Diamond => 3,
        }
    }

    pub const fn speed(self) -> f32 {
        match self {
            Self::Wood => 2.0,
            Self::Stone => 4.0,
            Self::Iron => 6.0,
            Self::Gold => 12.0,
            Self::Diamond => 8.0,
        }
    }

    pub const fn uses(self) -> u16 {
        match self {
            Self::Wood => 59,
            Self::Stone => 131,
            Self::Iron => 250,
            Self::Gold => 32,
            Self::Diamond => 1561,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Wood => "wood",
            Self::Stone => "stone",
            Self::Iron => "iron",
            Self::Gold => "gold",
            Self::Diamond => "diamond",
        }
    }
}

/// A tool: its kind and the material it is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Tool {
    pub kind: ToolKind,
    pub tier: ToolTier,
}

/// The four 1.8 armour slots. There is deliberately no offhand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ArmorSlot {
    Helmet,
    Chestplate,
    Leggings,
    Boots,
}

impl ArmorSlot {
    /// Flat inventory index, matching 1.8's `armorInventory` order
    /// (boots, leggings, chestplate, helmet) and this crate's 36 + 4 layout.
    pub const fn index(self) -> usize {
        use crate::inventory::{ARMOR_SLOTS, MAIN_SLOTS};
        const { assert!(ARMOR_SLOTS == 4) };
        MAIN_SLOTS
            + match self {
                Self::Boots => 0,
                Self::Leggings => 1,
                Self::Chestplate => 2,
                Self::Helmet => 3,
            }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Helmet => "helmet",
            Self::Chestplate => "chestplate",
            Self::Leggings => "leggings",
            Self::Boots => "boots",
        }
    }
}

/// One row of the item table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemDef {
    pub id: ItemId,
    pub name: &'static str,
    pub stack_size: u8,
    /// 0 for stackable items, otherwise the 1.8 durability (`getMaxDamage`).
    pub max_damage: u16,
    pub tool: Option<Tool>,
    pub armor: Option<ArmorSlot>,
    pub certainty: Certainty,
}

impl ItemDef {
    pub const fn is_tool(self) -> bool {
        self.tool.is_some()
    }

    pub const fn is_armor(self) -> bool {
        self.armor.is_some()
    }

    pub const fn is_block(self) -> bool {
        self.id.get() < 256
    }

    /// `getMaxStackSize`, clamped to 1.8's legal range.
    pub const fn max_stack_size(self) -> u8 {
        self.stack_size
    }
}

// --- const constructors --------------------------------------------------

const fn plain(id: ItemId, name: &'static str) -> ItemDef {
    ItemDef {
        id,
        name,
        stack_size: 64,
        max_damage: 0,
        tool: None,
        armor: None,
        certainty: Certainty::Certain,
    }
}

const fn durable(id: ItemId, name: &'static str, max_damage: u16) -> ItemDef {
    ItemDef {
        id,
        name,
        stack_size: 1,
        max_damage,
        tool: None,
        armor: None,
        certainty: Certainty::Certain,
    }
}

const fn tool_item(id: ItemId, name: &'static str, kind: ToolKind, tier: ToolTier) -> ItemDef {
    ItemDef {
        id,
        name,
        stack_size: 1,
        max_damage: tier.uses(),
        tool: Some(Tool { kind, tier }),
        armor: None,
        certainty: Certainty::Certain,
    }
}

const fn armor_item(id: ItemId, name: &'static str, slot: ArmorSlot, max_damage: u16) -> ItemDef {
    ItemDef {
        id,
        name,
        stack_size: 1,
        max_damage,
        tool: None,
        armor: Some(slot),
        certainty: Certainty::Certain,
    }
}

const fn uncertain(mut def: ItemDef, reason: &'static str) -> ItemDef {
    def.certainty = Certainty::Uncertain(reason);
    def
}

/// The 25 non-block items this first table defines.
pub static ITEMS: &[ItemDef] = &[
    tool_item(
        ItemId::IRON_SHOVEL,
        "iron_shovel",
        ToolKind::Shovel,
        ToolTier::Iron,
    ),
    tool_item(
        ItemId::IRON_PICKAXE,
        "iron_pickaxe",
        ToolKind::Pickaxe,
        ToolTier::Iron,
    ),
    tool_item(ItemId::IRON_AXE, "iron_axe", ToolKind::Axe, ToolTier::Iron),
    uncertain(
        durable(ItemId::FLINT_AND_STEEL, "flint_and_steel", 64),
        "1.8.9 gives it 64 uses by setting max damage explicitly; recorded as \
         max_damage = 64 here but not checked against a jar",
    ),
    plain(ItemId::COAL, "coal"),
    plain(ItemId::DIAMOND, "diamond"),
    plain(ItemId::IRON_INGOT, "iron_ingot"),
    tool_item(
        ItemId::IRON_SWORD,
        "iron_sword",
        ToolKind::Sword,
        ToolTier::Iron,
    ),
    tool_item(
        ItemId::WOOD_SWORD,
        "wood_sword",
        ToolKind::Sword,
        ToolTier::Wood,
    ),
    tool_item(
        ItemId::WOOD_PICKAXE,
        "wood_pickaxe",
        ToolKind::Pickaxe,
        ToolTier::Wood,
    ),
    tool_item(
        ItemId::STONE_PICKAXE,
        "stone_pickaxe",
        ToolKind::Pickaxe,
        ToolTier::Stone,
    ),
    tool_item(
        ItemId::DIAMOND_SWORD,
        "diamond_sword",
        ToolKind::Sword,
        ToolTier::Diamond,
    ),
    tool_item(
        ItemId::DIAMOND_PICKAXE,
        "diamond_pickaxe",
        ToolKind::Pickaxe,
        ToolTier::Diamond,
    ),
    plain(ItemId::APPLE, "apple"),
    plain(ItemId::STICK, "stick"),
    plain(ItemId::WHEAT, "wheat"),
    plain(ItemId::BREAD, "bread"),
    armor_item(
        ItemId::LEATHER_HELMET,
        "leather_helmet",
        ArmorSlot::Helmet,
        55,
    ),
    armor_item(
        ItemId::LEATHER_CHESTPLATE,
        "leather_chestplate",
        ArmorSlot::Chestplate,
        80,
    ),
    armor_item(ItemId::IRON_HELMET, "iron_helmet", ArmorSlot::Helmet, 165),
    armor_item(
        ItemId::DIAMOND_CHESTPLATE,
        "diamond_chestplate",
        ArmorSlot::Chestplate,
        528,
    ),
    plain(ItemId::FLINT, "flint"),
    plain(ItemId::LEATHER, "leather"),
    plain(ItemId::BRICK, "brick"),
    plain(ItemId::PAPER, "paper"),
    plain(ItemId::BOOK, "book"),
];

/// The item table (no blocks; use [`crate::blocks`] for those).
pub fn items() -> &'static [ItemDef] {
    ITEMS
}

/// Look an item up by id. Block ids are not in this table.
pub fn item(id: ItemId) -> Option<&'static ItemDef> {
    ITEMS.iter().find(|def| def.id == id).or_else(|| {
        crate::generated::ITEM_DEFS_ALL
            .iter()
            .find(|def| def.id == id)
    })
}

/// `getMaxStackSize` for any id: 64 for block items, the table value for
/// items, and 64 for an unknown id so a stray stack cannot vanish.
pub fn stack_size(id: ItemId) -> u8 {
    item(id).map_or(64, |def| def.stack_size)
}

/// The tool a stack of this id is, if any.
pub fn tool(id: ItemId) -> Option<Tool> {
    item(id).and_then(|def| def.tool)
}

/// The armour slot this id belongs in, if any.
pub fn armor_slot(id: ItemId) -> Option<ArmorSlot> {
    item(id).and_then(|def| def.armor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_ids_are_unique_and_above_the_block_range() {
        let mut ids: Vec<u16> = ITEMS.iter().map(|d| d.id.get()).collect();
        ids.sort_unstable();
        let before = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), before, "duplicate item id in ITEMS");
        assert!(
            ids.iter().all(|&id| id >= 256),
            "an item id is in block range"
        );
    }

    #[test]
    fn stack_sizes_are_one_or_sixty_four() {
        for def in ITEMS {
            assert!(
                def.stack_size == 1 || def.stack_size == 64,
                "{} has stack size {}",
                def.name,
                def.stack_size
            );
            assert_eq!(def.max_damage > 0, def.stack_size == 1, "{}", def.name);
        }
    }

    #[test]
    fn tools_are_unstackable_and_have_their_tier_durability() {
        for def in ITEMS.iter().filter(|d| d.is_tool()) {
            let tool = def.tool.expect("is_tool");
            assert_eq!(def.stack_size, 1, "{}", def.name);
            assert_eq!(def.max_damage, tool.tier.uses(), "{}", def.name);
        }
    }

    #[test]
    fn armour_is_unstackable_and_has_durability() {
        for def in ITEMS.iter().filter(|d| d.is_armor()) {
            assert_eq!(def.stack_size, 1, "{}", def.name);
            assert!(def.max_damage > 0, "{}", def.name);
        }
        assert_eq!(armor_slot(ItemId::LEATHER_HELMET), Some(ArmorSlot::Helmet));
        assert_eq!(armor_slot(ItemId::STONE), None);
    }

    #[test]
    fn tool_material_rows_match_1_8_9() {
        assert_eq!(ToolTier::Wood.level(), 0);
        assert_eq!(ToolTier::Gold.level(), 0);
        assert_eq!(ToolTier::Stone.level(), 1);
        assert_eq!(ToolTier::Iron.level(), 2);
        assert_eq!(ToolTier::Diamond.level(), 3);
        assert_eq!(ToolTier::Wood.speed(), 2.0);
        assert_eq!(ToolTier::Stone.speed(), 4.0);
        assert_eq!(ToolTier::Iron.speed(), 6.0);
        assert_eq!(ToolTier::Gold.speed(), 12.0);
        assert_eq!(ToolTier::Diamond.speed(), 8.0);
        assert_eq!(ToolTier::Diamond.uses(), 1561);
        assert_eq!(ToolTier::Gold.uses(), 32);
    }

    #[test]
    fn armor_slot_indices_are_the_last_four() {
        use crate::inventory::{MAIN_SLOTS, TOTAL_SLOTS};
        assert_eq!(ArmorSlot::Boots.index(), MAIN_SLOTS);
        assert_eq!(ArmorSlot::Leggings.index(), MAIN_SLOTS + 1);
        assert_eq!(ArmorSlot::Chestplate.index(), MAIN_SLOTS + 2);
        assert_eq!(ArmorSlot::Helmet.index(), MAIN_SLOTS + 3);
        assert_eq!(ArmorSlot::Helmet.index(), TOTAL_SLOTS - 1);
    }
}
