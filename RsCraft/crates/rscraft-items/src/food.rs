//! 1.8.9 food values.
//!
//! Hunger and saturation come from `ItemFood.getHealAmount` /
//! `getSaturationModifier`, read by the probe. `always_edible` has no public
//! getter in 1.8.9, so golden apples and the other always-edible entries are
//! marked [`Certainty::Uncertain`].

use crate::Certainty;
use crate::item::ItemId;

/// One edible item.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FoodEntry {
    pub id: ItemId,
    /// Half-shanks restored (`getHealAmount`).
    pub hunger: u8,
    /// Saturation modifier; the saturation restored is `hunger * modifier * 2`.
    pub saturation: f32,
    pub wolf_food: bool,
    /// Whether it can be eaten with a full hunger bar.
    pub always_edible: bool,
    pub certainty: Certainty,
}

pub use crate::generated::FOOD_TABLE;

/// Every edible item.
pub fn foods() -> &'static [FoodEntry] {
    FOOD_TABLE
}

/// The food facts for an id, if it is edible.
pub fn food(id: ItemId) -> Option<&'static FoodEntry> {
    FOOD_TABLE.iter().find(|entry| entry.id == id)
}

/// Saturation points restored by one item, `hunger * modifier * 2`.
pub fn saturation_restored(id: ItemId) -> Option<f32> {
    food(id).map(|entry| f32::from(entry.hunger) * entry.saturation * 2.0)
}
