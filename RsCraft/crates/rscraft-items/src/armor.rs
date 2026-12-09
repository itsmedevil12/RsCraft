//! 1.8.9 armour defence values.
//!
//! `defense` is `ItemArmor.damageReduceAmount`, the number of armour points a
//! piece contributes; `max_damage` is its durability. 1.8 has no armour
//! toughness (that arrived in 1.9), so it is recorded as 0.

use crate::Certainty;
use crate::item::{ArmorSlot, ItemId};

/// One armour piece.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArmorEntry {
    pub id: ItemId,
    pub slot: ArmorSlot,
    /// Armour points (1.8's `damageReduceAmount`).
    pub defense: u8,
    pub max_damage: u16,
    /// `leather`, `chainmail`, `iron`, `gold`, `diamond`.
    pub material: &'static str,
    /// Always 0 in 1.8.9; kept so a 1.9 table can fill it in.
    pub toughness: f32,
    pub certainty: Certainty,
}

pub use crate::generated::ARMOR_TABLE;

/// Every armour piece.
pub fn armors() -> &'static [ArmorEntry] {
    ARMOR_TABLE
}

/// The armour facts for an id, if it is a piece.
pub fn armor(id: ItemId) -> Option<&'static ArmorEntry> {
    ARMOR_TABLE.iter().find(|entry| entry.id == id)
}

/// Total armour points for equipped pieces, in any order.
pub fn defense_points(pieces: &[ItemId]) -> u32 {
    pieces
        .iter()
        .filter_map(|&id| armor(id))
        .map(|entry| u32::from(entry.defense))
        .sum()
}
