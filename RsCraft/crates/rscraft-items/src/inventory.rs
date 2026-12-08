//! The player inventory: 36 main slots plus 4 armour slots. No offhand.
//!
//! 1.8.9's `InventoryPlayer` has `mainInventory[36]` and `armorInventory[4]`,
//! and nothing else for a player. Offhand arrives in 1.9 as slot 40; this crate
//! deliberately has no slot 40, and a test asserts it.
//!
//! Flat slot numbering used here:
//!
//! | slots | contents |
//! |---|---|
//! | `0..=8` | hotbar |
//! | `9..=35` | main inventory |
//! | `36` | boots |
//! | `37` | leggings |
//! | `38` | chestplate |
//! | `39` | helmet |
//!
//! That matches the audit's "slots 0..39" layout and 1.8's `armorInventory`
//! order (boots first).

use crate::item::{ArmorSlot, ItemId, armor_slot};
use crate::stack::ItemStack;

/// Main inventory slots, hotbar included.
pub const MAIN_SLOTS: usize = 36;
/// Hotbar slots: the first nine main slots.
pub const HOTBAR_SLOTS: usize = 9;
/// Armour slots: boots, leggings, chestplate, helmet.
pub const ARMOR_SLOTS: usize = 4;
/// 36 + 4. There is no slot 40.
pub const TOTAL_SLOTS: usize = MAIN_SLOTS + ARMOR_SLOTS;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Inventory {
    slots: [Option<ItemStack>; TOTAL_SLOTS],
    selected: u8,
}

impl Default for Inventory {
    fn default() -> Self {
        Self {
            slots: [None; TOTAL_SLOTS],
            selected: 0,
        }
    }
}

impl Inventory {
    pub fn new() -> Self {
        Self::default()
    }

    /// The stack in a flat slot, or `None` when the slot is empty or does not
    /// exist (including slot 40, the offhand 1.8 does not have).
    pub fn get(&self, slot: usize) -> Option<ItemStack> {
        self.slots.get(slot).copied().flatten()
    }

    /// Put a stack in a flat slot, or clear it with `None`.
    ///
    /// Returns `false` for an out-of-range slot. A zero-count stack clears the
    /// slot. This is the raw accessor; use [`Self::set_armor`] when the armour
    /// slot must match the item.
    pub fn set(&mut self, slot: usize, stack: Option<ItemStack>) -> bool {
        if slot >= TOTAL_SLOTS {
            return false;
        }
        self.slots[slot] = stack.filter(|s| !s.is_empty());
        true
    }

    /// Remove and return the stack in a slot.
    pub fn take(&mut self, slot: usize) -> Option<ItemStack> {
        if slot >= TOTAL_SLOTS {
            return None;
        }
        self.slots[slot].take()
    }

    /// The selected hotbar index, `0..=8`.
    pub const fn selected_slot(&self) -> u8 {
        self.selected
    }

    /// Select a hotbar slot. Out-of-range values are ignored.
    pub fn select(&mut self, slot: u8) -> bool {
        if (slot as usize) < HOTBAR_SLOTS {
            self.selected = slot;
            true
        } else {
            false
        }
    }

    /// The stack in the selected hotbar slot, i.e. the held item.
    pub fn held(&self) -> Option<ItemStack> {
        self.get(self.selected as usize)
    }

    /// The stack in an armour slot.
    pub fn armor(&self, slot: ArmorSlot) -> Option<ItemStack> {
        self.get(slot.index())
    }

    /// Equip or clear an armour slot. An item whose [`crate::item::ArmorSlot`]
    /// does not match the slot is rejected and leaves the inventory unchanged.
    pub fn set_armor(&mut self, slot: ArmorSlot, stack: Option<ItemStack>) -> bool {
        if let Some(stack) = stack {
            if armor_slot(stack.item()) != Some(slot) {
                return false;
            }
        }
        self.set(slot.index(), stack)
    }

    /// How many of `item` the inventory holds, armour included.
    pub fn count(&self, item: ItemId) -> u32 {
        self.slots
            .iter()
            .flatten()
            .filter(|s| s.item() == item)
            .map(|s| u32::from(s.count()))
            .sum()
    }

    /// Whether every slot is empty.
    pub fn is_empty(&self) -> bool {
        self.slots.iter().all(Option::is_none)
    }

    /// 1.8 `InventoryPlayer.addItemStackToInventory`: fill matching stacks
    /// first, then the first empty main slot (hotbar first), and return the
    /// count that did not fit. Armour slots are never filled automatically.
    pub fn add(&mut self, stack: ItemStack) -> u8 {
        if stack.is_empty() {
            return 0;
        }
        let mut remaining = stack.count();

        // Merge into existing stacks of the same item and damage, in slot
        // order, the way storePartialItemStack does.
        for slot in 0..MAIN_SLOTS {
            if remaining == 0 {
                break;
            }
            let Some(existing) = self.slots[slot] else {
                continue;
            };
            if !existing.same_item(stack) {
                continue;
            }
            let room = existing.max_stack_size().saturating_sub(existing.count());
            if room == 0 {
                continue;
            }
            let moved = remaining.min(room);
            self.slots[slot] = Some(existing.with_count(existing.count() + moved));
            remaining -= moved;
        }

        // Then first empty main slot, hotbar before main inventory.
        for slot in 0..MAIN_SLOTS {
            if remaining == 0 {
                break;
            }
            if self.slots[slot].is_some() {
                continue;
            }
            let max = stack.max_stack_size();
            let moved = remaining.min(max);
            self.slots[slot] = Some(stack.with_count(moved));
            remaining -= moved;
        }

        remaining
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_are_forty_slots_and_no_offhand() {
        assert_eq!(MAIN_SLOTS, 36);
        assert_eq!(ARMOR_SLOTS, 4);
        assert_eq!(TOTAL_SLOTS, 40);

        let mut inv = Inventory::new();
        assert!(inv.set(39, Some(ItemStack::new(ItemId::STONE, 1))));
        assert!(!inv.set(40, Some(ItemStack::new(ItemId::STONE, 1))));
        assert_eq!(inv.get(40), None);
    }

    #[test]
    fn add_fills_the_hotbar_before_the_main_inventory() {
        let mut inv = Inventory::new();
        assert_eq!(inv.add(ItemStack::new(ItemId::STONE, 64)), 0);
        assert_eq!(inv.get(0).map(ItemStack::item), Some(ItemId::STONE));
        assert_eq!(inv.add(ItemStack::new(ItemId::DIRT, 64)), 0);
        assert_eq!(inv.get(1).map(ItemStack::item), Some(ItemId::DIRT));
    }

    #[test]
    fn add_merges_partial_stacks_before_using_empty_slots() {
        let mut inv = Inventory::new();
        inv.set(3, Some(ItemStack::new(ItemId::STONE, 60)));
        assert_eq!(inv.add(ItemStack::new(ItemId::STONE, 10)), 0);
        assert_eq!(inv.get(3).map(ItemStack::count), Some(64));
        assert_eq!(inv.get(0).map(ItemStack::count), Some(6));
    }

    #[test]
    fn add_returns_the_leftover_when_full() {
        let mut inv = Inventory::new();
        for slot in 0..MAIN_SLOTS {
            inv.set(slot, Some(ItemStack::new(ItemId::STONE, 64)));
        }
        assert_eq!(inv.add(ItemStack::new(ItemId::STONE, 5)), 5);
        assert_eq!(inv.count(ItemId::STONE), 36 * 64);
    }

    #[test]
    fn damaged_stacks_do_not_merge_with_fresh_ones() {
        let mut inv = Inventory::new();
        inv.set(0, Some(ItemStack::with_meta(ItemId::IRON_PICKAXE, 1, 3)));
        assert_eq!(inv.add(ItemStack::new(ItemId::IRON_PICKAXE, 1)), 0);
        assert_eq!(inv.get(1).map(ItemStack::damage), Some(0));
    }

    #[test]
    fn armour_slots_validate_the_item() {
        let mut inv = Inventory::new();
        assert!(inv.set_armor(
            ArmorSlot::Helmet,
            Some(ItemStack::new(ItemId::IRON_HELMET, 1))
        ));
        assert_eq!(
            inv.get(ArmorSlot::Helmet.index()),
            inv.armor(ArmorSlot::Helmet)
        );
        assert!(!inv.set_armor(
            ArmorSlot::Boots,
            Some(ItemStack::new(ItemId::IRON_HELMET, 1))
        ));
        assert_eq!(inv.armor(ArmorSlot::Boots), None);
        assert!(inv.set_armor(ArmorSlot::Helmet, None));
        assert_eq!(inv.armor(ArmorSlot::Helmet), None);
    }

    #[test]
    fn hotbar_selection_is_bounded() {
        let mut inv = Inventory::new();
        assert!(!inv.select(9));
        assert!(inv.select(8));
        assert_eq!(inv.selected_slot(), 8);
        assert_eq!(inv.held(), None);
        inv.add(ItemStack::new(ItemId::TORCH, 4));
        // The torch went to slot 0, not the selected slot 8.
        assert_eq!(inv.held(), None);
        assert!(inv.select(0));
        assert_eq!(inv.held().map(ItemStack::item), Some(ItemId::TORCH));
    }

    #[test]
    fn take_clears_the_slot() {
        let mut inv = Inventory::new();
        inv.add(ItemStack::new(ItemId::STONE, 3));
        assert_eq!(inv.take(0).map(ItemStack::count), Some(3));
        assert_eq!(inv.get(0), None);
    }
}
