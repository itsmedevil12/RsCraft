//! 1.8.9 furnace fuel burn times.
//!
//! From `TileEntityFurnace.getItemBurnTime`, one entry per (id, metadata) pair
//! the jar answers for. Entries that apply to every metadata value are stored
//! with `meta: None` by the generator.

use crate::item::ItemId;

/// One fuel entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FuelEntry {
    pub item: ItemId,
    /// `None` matches any metadata.
    pub meta: Option<u8>,
    pub ticks: u16,
}

pub use crate::generated::FUEL_TABLE;

/// Every fuel the jar knows.
pub fn fuels() -> &'static [FuelEntry] {
    FUEL_TABLE
}

/// Burn time in ticks for an item and metadata value.
pub fn fuel_ticks(id: ItemId, meta: u8) -> Option<u16> {
    FUEL_TABLE
        .iter()
        .find(|entry| entry.item == id && entry.meta.is_none_or(|m| m == meta))
        .map(|entry| entry.ticks)
}

/// Whether the item burns at all.
pub fn is_fuel(id: ItemId, meta: u8) -> bool {
    fuel_ticks(id, meta).is_some()
}
