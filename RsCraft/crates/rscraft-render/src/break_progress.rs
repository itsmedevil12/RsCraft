//! Hold-to-break progress, in 1.8 ticks.
//!
//! 1.8 accumulates damage per tick while the same block is targeted. Changing
//! the target, the held item, or the block state resets the progress. The
//! caller supplies the total from [`rscraft_items::break_ticks`], so this module
//! stays a pure clock and is testable without a window or a world.

use rscraft_items::ItemStack;

/// Everything that resets a break when it changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BreakKey {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    /// The packed `id << 4 | meta` block state.
    pub block: u16,
    /// Item id and damage of the held stack.
    pub held: Option<(u16, u16)>,
}

impl BreakKey {
    pub fn new(x: i32, y: i32, z: i32, block: u16, held: Option<ItemStack>) -> Self {
        Self {
            x,
            y,
            z,
            block,
            held: held.map(|stack| (stack.item().get(), stack.damage())),
        }
    }
}

/// The current break, from 0.0 to 1.0.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BreakProgress {
    key: Option<BreakKey>,
    /// Total ticks for the current block/tool; `0` means an instant break.
    total_ticks: u32,
    pub progress: f32,
}

impl BreakProgress {
    pub const fn is_active(&self) -> bool {
        self.key.is_some()
    }

    pub fn reset(&mut self) {
        self.key = None;
        self.total_ticks = 0;
        self.progress = 0.0;
    }

    /// Advance one frame.
    ///
    /// Returns `true` exactly when this frame completes the break. A changed
    /// target, held stack or total time resets to zero first. `total_ticks == 0`
    /// completes immediately (torches, saplings, hardness 0). `None` (bedrock,
    /// no target) never completes and clears the progress.
    pub fn tick(&mut self, key: Option<BreakKey>, total_ticks: Option<u32>, dt: f32) -> bool {
        let (Some(key), Some(total_ticks)) = (key, total_ticks) else {
            self.reset();
            return false;
        };
        if self.key != Some(key) || self.total_ticks != total_ticks {
            self.key = Some(key);
            self.total_ticks = total_ticks;
            self.progress = 0.0;
        }
        if total_ticks == 0 {
            self.progress = 1.0;
            return true;
        }
        if !dt.is_finite() || dt <= 0.0 {
            return false;
        }
        self.progress += dt * 20.0 / total_ticks as f32;
        if self.progress >= 1.0 {
            self.progress = 1.0;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rscraft_items::{ItemId, break_ticks};

    fn key(block: u16, held: Option<ItemStack>) -> BreakKey {
        BreakKey::new(0, 5, 0, block, held)
    }

    #[test]
    fn an_iron_pickaxe_on_stone_takes_eight_ticks() {
        let held = Some(ItemStack::new(ItemId::IRON_PICKAXE, 1));
        let ticks = break_ticks(ItemId::STONE, held.as_ref()).unwrap();
        assert_eq!(ticks, 8);
        let mut p = BreakProgress::default();
        assert!(!p.tick(Some(key(1 << 4, held)), Some(ticks), 0.2));
        assert!((p.progress - 0.5).abs() < 1e-6);
        assert!(!p.tick(Some(key(1 << 4, held)), Some(ticks), 0.19));
        assert!(p.tick(Some(key(1 << 4, held)), Some(ticks), 0.02));
        assert_eq!(p.progress, 1.0);
    }

    #[test]
    fn changing_any_part_of_the_key_resets() {
        let held = Some(ItemStack::new(ItemId::IRON_PICKAXE, 1));
        let mut p = BreakProgress::default();
        p.tick(Some(key(1 << 4, held)), Some(8), 0.2);
        assert!((p.progress - 0.5).abs() < 1e-6);

        // Different coordinates.
        let other = BreakKey::new(1, 5, 0, 1 << 4, held);
        assert!(!p.tick(Some(other), Some(8), 0.01));
        assert!((p.progress - 0.025).abs() < 1e-6);

        // Different held stack.
        let axe = Some(ItemStack::new(ItemId::IRON_AXE, 1));
        assert!(!p.tick(Some(key(1 << 4, axe)), Some(8), 0.01));
        assert!((p.progress - 0.025).abs() < 1e-6);

        // Different total (a tool swap that does not change the key by damage).
        assert!(!p.tick(Some(key(1 << 4, held)), Some(12), 0.01));
        assert!((p.progress - 0.016666_668).abs() < 1e-5);

        // No target resets completely.
        assert!(!p.tick(None, None, 1.0));
        assert!(!p.is_active());
        assert_eq!(p.progress, 0.0);
    }

    #[test]
    fn hardness_zero_breaks_immediately_and_bedrock_never_does() {
        let mut p = BreakProgress::default();
        assert!(p.tick(Some(key(50 << 4, None)), Some(0), 0.0));
        assert_eq!(p.progress, 1.0);

        p.reset();
        assert!(!p.tick(Some(key(7 << 4, None)), None, 1.0));
        assert!(!p.is_active());
        assert_eq!(p.progress, 0.0);
    }

    #[test]
    fn huge_frame_times_do_not_overshoot_the_progress_bar() {
        let held = Some(ItemStack::new(ItemId::DIAMOND_PICKAXE, 1));
        let mut p = BreakProgress::default();
        assert!(p.tick(Some(key(1 << 4, held)), Some(6), 10.0));
        assert_eq!(p.progress, 1.0);
    }
}
