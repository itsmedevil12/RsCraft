//! A 1.8.9 item stack: `{id, count, damage}`.
//!
//! `damage` is both durability damage for tools and armour and the
//! pre-flattening metadata value for blocks and items, exactly as 1.8's single
//! `ItemStack` field is used. NBT is out of scope.

use crate::item::{ItemId, stack_size};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct ItemStack {
    item: ItemId,
    count: u8,
    damage: u16,
}

impl ItemStack {
    /// A stack of `count` items with no damage.
    ///
    /// `count` is clamped to the item's maximum stack size. `count == 0`
    /// produces an empty stack; callers that store stacks should use `None`
    /// for an empty slot.
    pub fn new(item: ItemId, count: u8) -> Self {
        Self {
            item,
            count: count.min(stack_size(item)),
            damage: 0,
        }
    }

    /// A stack with an explicit metadata/damage value.
    pub fn with_meta(item: ItemId, count: u8, damage: u16) -> Self {
        Self::new(item, count).with_damage(damage)
    }

    pub const fn item(self) -> ItemId {
        self.item
    }

    pub const fn count(self) -> u8 {
        self.count
    }

    pub const fn damage(self) -> u16 {
        self.damage
    }

    pub const fn is_empty(self) -> bool {
        self.count == 0
    }

    /// The largest stack this item allows (64 for block items).
    pub fn max_stack_size(self) -> u8 {
        stack_size(self.item)
    }

    /// Vanilla's `ItemStack.areItemStacksEqual`: same item and same
    /// metadata/damage. Count is not part of stack identity.
    pub fn same_item(self, other: Self) -> bool {
        self.item == other.item && self.damage == other.damage
    }

    pub const fn with_count(mut self, count: u8) -> Self {
        self.count = count;
        self
    }

    pub const fn with_damage(mut self, damage: u16) -> Self {
        self.damage = damage;
        self
    }

    /// Whether this stack is a damaged (not fresh) copy of the same item.
    pub const fn is_damaged(self) -> bool {
        self.damage > 0
    }

    /// A readable `name xcount` string, for logs and test failures.
    pub fn describe(self) -> String {
        if self.damage == 0 {
            format!("{} x{}", self.item, self.count)
        } else {
            format!("{} x{} (damage {})", self.item, self.count, self.damage)
        }
    }
}

impl std::fmt::Debug for ItemStack {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.describe())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn count_is_clamped_to_the_stack_size() {
        assert_eq!(ItemStack::new(ItemId::STONE, 200).count(), 64);
        assert_eq!(ItemStack::new(ItemId::STONE, 64).count(), 64);
        assert_eq!(ItemStack::new(ItemId::DIAMOND_PICKAXE, 5).count(), 1);
        assert_eq!(ItemStack::new(ItemId::LEATHER_HELMET, 5).count(), 1);
        assert!(ItemStack::new(ItemId::STONE, 0).is_empty());
    }

    #[test]
    fn stack_identity_ignores_count_but_not_damage() {
        let a = ItemStack::new(ItemId::STONE, 1);
        let b = ItemStack::new(ItemId::STONE, 60);
        assert!(a.same_item(b));
        let damaged = a.with_damage(1);
        assert!(!a.same_item(damaged));
    }

    #[test]
    fn damage_is_independent_of_count() {
        let pick = ItemStack::with_meta(ItemId::IRON_PICKAXE, 1, 17);
        assert_eq!(pick.count(), 1);
        assert_eq!(pick.damage(), 17);
        assert!(pick.is_damaged());
    }
}
