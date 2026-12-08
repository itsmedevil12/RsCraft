//! A 1.8.9 item stack: `{id, count, damage}`.
//!
//! `damage` is both durability damage for tools and armour and the
//! pre-flattening metadata value for blocks and items, exactly as 1.8's single
//! `ItemStack` field is used. NBT is out of scope.

use crate::item::{ItemId, item, stack_size};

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

    /// This item's maximum damage (0 when it has no durability).
    pub fn max_damage(self) -> u16 {
        item(self.item).map_or(0, |def| def.max_damage)
    }

    /// Whether this stack has durability to lose (tools and armour).
    pub fn is_damageable(self) -> bool {
        self.max_damage() > 0
    }

    /// Apply `amount` points of durability wear, returning `true` if the stack
    /// broke.
    ///
    /// This follows 1.8 `ItemStack.func_96631_a` exactly: damage is added and
    /// the stack breaks only when the total is **greater than** the maximum
    /// damage, not when it reaches it. The decompiled method returns
    /// `this.field_77991_e > this.func_77958_k()`; a probe against the official
    /// 1.8.9 jar confirms an iron pickaxe (max 250) survives at 250 damage and
    /// breaks on point 251, and a diamond pickaxe (max 1561) breaks on 1562.
    ///
    /// On a break the count is decremented (vanilla then zeroes it if it went
    /// negative) and the damage is reset. Creative mode and Unbreaking are not
    /// modelled.
    pub fn damage_item(&mut self, amount: u16) -> bool {
        if amount == 0 || self.is_empty() || !self.is_damageable() {
            return false;
        }
        self.damage = self.damage.saturating_add(amount);
        if self.damage > self.max_damage() {
            self.count = self.count.saturating_sub(1);
            self.damage = 0;
            true
        } else {
            false
        }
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

    #[test]
    fn tools_break_only_past_their_max_damage_like_1_8_9() {
        // 1.8's ItemStack.func_96631_a tests `damage > maxDamage`, so the
        // point that reaches the maximum is survived and the next one breaks.
        let mut iron = ItemStack::new(ItemId::IRON_PICKAXE, 1);
        assert_eq!(iron.max_damage(), 250);
        assert!(!iron.damage_item(250));
        assert_eq!(iron.damage(), 250);
        assert_eq!(iron.count(), 1);
        assert!(iron.damage_item(1));
        assert_eq!(iron.count(), 0);
        assert_eq!(iron.damage(), 0);

        let mut diamond = ItemStack::new(ItemId::DIAMOND_PICKAXE, 1);
        assert_eq!(diamond.max_damage(), 1561);
        assert!(!diamond.damage_item(1561));
        assert!(diamond.damage_item(1));
        assert!(diamond.is_empty());
    }

    #[test]
    fn a_large_damage_step_can_skip_the_maximum() {
        let mut pick = ItemStack::with_meta(ItemId::IRON_PICKAXE, 1, 249);
        assert!(pick.damage_item(2));
        assert!(pick.is_empty());
    }

    #[test]
    fn items_without_durability_ignore_damage() {
        let mut stone = ItemStack::new(ItemId::STONE, 3);
        assert!(!stone.is_damageable());
        assert!(!stone.damage_item(1));
        assert_eq!(stone.damage(), 0);
        assert_eq!(stone.count(), 3);
    }

    #[test]
    fn zero_damage_and_empty_stacks_are_no_ops() {
        let mut pick = ItemStack::new(ItemId::IRON_PICKAXE, 1);
        assert!(!pick.damage_item(0));
        assert_eq!(pick.damage(), 0);
        let mut empty = ItemStack::new(ItemId::IRON_PICKAXE, 0);
        assert!(!empty.damage_item(1));
        assert_eq!(empty.damage(), 0);
    }

    #[test]
    fn armour_uses_the_same_durability_field() {
        let mut helmet = ItemStack::new(ItemId::IRON_HELMET, 1);
        assert_eq!(helmet.max_damage(), 165);
        assert!(!helmet.damage_item(165));
        assert!(helmet.damage_item(1));
        assert!(helmet.is_empty());
    }
}
