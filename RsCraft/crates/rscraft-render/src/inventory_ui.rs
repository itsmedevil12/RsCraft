//! The touch inventory screen and crafting grids.
//!
//! The screen is a 2×2 or 3×3 crafting grid, an output slot, the 27 main
//! inventory slots and the 9 hotbar slots. Touch is tap-to-move: tap a slot to
//! pick up its stack, tap a crafting cell to put it down, tap the output to
//! craft into the cursor, then tap an inventory slot to store the result.
//!
//! There is no text and no drag gestures. Everything is a rectangle and an item
//! swatch, which keeps it usable on a phone and testable without a GPU.

use crate::palette::item_color;
use crate::ui::Overlay;
use rscraft_items::{
    CraftingGrid, Inventory, ItemId, ItemStack, craft_and_consume_within, craft_within,
};
use rscraft_world::Block;

/// Width and height of a crafting-table grid.
pub const CRAFT_TABLE_SIZE: usize = 3;
/// The player inventory's built-in 2×2 grid.
pub const CRAFT_INVENTORY_SIZE: usize = 2;

/// A slot the screen can be tapped on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SlotTarget {
    /// A flat inventory slot, 0..36 (hotbar first).
    Inventory(usize),
    /// A crafting cell, `(row, col)`.
    Craft(usize, usize),
    /// The crafting result.
    Output,
    /// Close the screen.
    Close,
}

/// One screen rectangle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SlotRect {
    pub target: SlotTarget,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl SlotRect {
    pub fn contains(&self, pos: (f64, f64)) -> bool {
        pos.0 >= f64::from(self.x0)
            && pos.0 <= f64::from(self.x1)
            && pos.1 >= f64::from(self.y0)
            && pos.1 <= f64::from(self.y1)
    }

    #[cfg(test)]
    fn centre(&self) -> (f64, f64) {
        (
            f64::from((self.x0 + self.x1) * 0.5),
            f64::from((self.y0 + self.y1) * 0.5),
        )
    }
}

/// Pixel layout for one screen size and crafting-grid size.
#[derive(Clone, Debug, PartialEq)]
pub struct InventoryLayout {
    pub width: f32,
    pub height: f32,
    pub panel: [f32; 4],
    pub craft_size: usize,
    pub slots: Vec<SlotRect>,
}

impl InventoryLayout {
    pub fn new(width: f32, height: f32, craft_size: usize) -> Self {
        let width = width.max(1.0);
        let height = height.max(1.0);
        let craft_size = craft_size.clamp(CRAFT_INVENTORY_SIZE, CRAFT_TABLE_SIZE);
        let slot = ((width * 0.82) / 9.9)
            .min((height * 0.62) / (craft_size as f32 + 5.0))
            .clamp(18.0, 72.0);
        let gap = (slot * 0.08).max(1.0);
        let main_w = 9.0 * slot + 8.0 * gap;
        let craft_w = craft_size as f32 * slot + (craft_size as f32 - 1.0) * gap;
        let content_w = main_w.max(craft_w + 2.0 * slot + gap);
        let left = (width - content_w) * 0.5;
        let top = (height - (craft_size as f32 + 5.0) * slot) * 0.5;
        let craft_x = left;
        let craft_y = top;
        let output_x = left + craft_w + 2.0 * slot;
        let main_y =
            craft_y + craft_size as f32 * slot + (craft_size as f32 - 1.0) * gap + slot * 0.8;
        let hotbar_y = main_y + 3.0 * slot + 2.0 * gap + slot * 0.8;
        let panel = [
            left - slot * 0.5,
            top - slot * 0.7,
            left + content_w + slot * 0.5,
            hotbar_y + slot + slot * 0.5,
        ];

        let mut slots = Vec::new();
        let rect = |target, x, y, w, h| SlotRect {
            target,
            x0: x,
            y0: y,
            x1: x + w,
            y1: y + h,
        };
        for row in 0..craft_size {
            for col in 0..craft_size {
                slots.push(rect(
                    SlotTarget::Craft(row, col),
                    craft_x + col as f32 * (slot + gap),
                    craft_y + row as f32 * (slot + gap),
                    slot,
                    slot,
                ));
            }
        }
        slots.push(rect(SlotTarget::Output, output_x, craft_y, slot, slot));
        for slot_index in 9..36 {
            let i = slot_index - 9;
            let row = (i / 9) as f32;
            let col = (i % 9) as f32;
            slots.push(rect(
                SlotTarget::Inventory(slot_index),
                left + col * (slot + gap),
                main_y + row * (slot + gap),
                slot,
                slot,
            ));
        }
        for slot_index in 0..9 {
            slots.push(rect(
                SlotTarget::Inventory(slot_index),
                left + slot_index as f32 * (slot + gap),
                hotbar_y,
                slot,
                slot,
            ));
        }
        slots.push(rect(
            SlotTarget::Close,
            panel[2] - slot * 0.8,
            panel[1] + slot * 0.2,
            slot * 0.55,
            slot * 0.55,
        ));

        Self {
            width,
            height,
            panel,
            craft_size,
            slots,
        }
    }

    /// The target under a touch position.
    pub fn slot_at(&self, pos: (f64, f64)) -> Option<SlotTarget> {
        self.slots
            .iter()
            .find(|rect| rect.contains(pos))
            .map(|rect| rect.target)
    }

    /// The rectangle for a target, if the current grid has it.
    pub fn rect_of(&self, target: SlotTarget) -> Option<&SlotRect> {
        self.slots.iter().find(|rect| rect.target == target)
    }
}

/// The live state of the inventory screen.
#[derive(Clone, Debug, PartialEq)]
pub struct InventoryScreen {
    pub open: bool,
    pub craft_size: usize,
    pub grid: CraftingGrid,
    /// The stack carried by the finger, Minecraft's held item stack.
    pub cursor: Option<ItemStack>,
    /// Last tap position, for drawing the carried stack.
    pub pointer: (f32, f32),
}

impl Default for InventoryScreen {
    fn default() -> Self {
        Self {
            open: false,
            craft_size: CRAFT_INVENTORY_SIZE,
            grid: CraftingGrid::new(),
            cursor: None,
            pointer: (0.0, 0.0),
        }
    }
}

impl InventoryScreen {
    /// Open the screen. `craft_size` is 3 when a crafting table is in reach and
    /// 2 otherwise; the grid is kept across openings so an interrupted craft
    /// does not vanish.
    pub fn open(&mut self, craft_size: usize) {
        self.open = true;
        self.craft_size = craft_size.clamp(CRAFT_INVENTORY_SIZE, CRAFT_TABLE_SIZE);
    }

    /// The output preview for the current grid.
    pub fn result(&self) -> Option<ItemStack> {
        craft_within(&self.grid, self.craft_size)
    }

    /// Handle one tap.
    pub fn tap(&mut self, pos: (f64, f64), layout: &InventoryLayout, inventory: &mut Inventory) {
        if !self.open {
            return;
        }
        self.pointer = (pos.0 as f32, pos.1 as f32);
        let Some(target) = layout.slot_at(pos) else {
            return;
        };
        match target {
            SlotTarget::Close => self.close(inventory),
            SlotTarget::Inventory(slot) => self.tap_inventory(slot, inventory),
            SlotTarget::Craft(row, col) => self.tap_craft(row, col),
            SlotTarget::Output => self.tap_output(),
        }
    }

    fn tap_inventory(&mut self, slot: usize, inventory: &mut Inventory) {
        let existing = inventory.get(slot);
        match (self.cursor, existing) {
            (None, Some(_)) => {
                self.cursor = inventory.take(slot);
            }
            (Some(cursor), None) => {
                inventory.set(slot, Some(cursor));
                self.cursor = None;
            }
            (Some(cursor), Some(existing)) if cursor.same_item(existing) => {
                let room = existing.max_stack_size().saturating_sub(existing.count());
                if room == 0 {
                    return;
                }
                let moved = cursor.count().min(room);
                inventory.set(slot, Some(existing.with_count(existing.count() + moved)));
                let left = cursor.count() - moved;
                self.cursor = (left > 0).then(|| cursor.with_count(left));
            }
            (Some(cursor), Some(existing)) => {
                // Swap, which also lets the player put a tool back.
                inventory.set(slot, Some(cursor));
                self.cursor = Some(existing);
            }
            (None, None) => {}
        }
    }

    fn tap_craft(&mut self, row: usize, col: usize) {
        if row >= self.craft_size || col >= self.craft_size {
            return;
        }
        let existing = self.grid.get(row, col);
        match (self.cursor, existing) {
            (None, Some(_)) => {
                self.cursor = self.grid.get(row, col);
                self.grid.set(row, col, None);
            }
            (Some(cursor), None) => {
                // One item per tap, like a drag in vanilla; the rest stays on
                // the cursor so a 2×2 or 3×3 pattern is quick to fill.
                self.grid.set(row, col, Some(cursor.with_count(1)));
                let left = cursor.count() - 1;
                self.cursor = (left > 0).then(|| cursor.with_count(left));
            }
            (Some(cursor), Some(existing)) if cursor.same_item(existing) => {
                let room = existing.max_stack_size().saturating_sub(existing.count());
                if room == 0 {
                    return;
                }
                let moved = cursor.count().min(room);
                self.grid.set(
                    row,
                    col,
                    Some(existing.with_count(existing.count() + moved)),
                );
                let left = cursor.count() - moved;
                self.cursor = (left > 0).then(|| cursor.with_count(left));
            }
            _ => {}
        }
    }

    fn tap_output(&mut self) {
        let Some(preview) = self.result() else {
            return;
        };
        if let Some(cursor) = self.cursor {
            if !cursor.same_item(preview)
                || cursor.count() + preview.count() > cursor.max_stack_size()
            {
                return;
            }
        }
        let Some(crafted) = craft_and_consume_within(&mut self.grid, self.craft_size) else {
            return;
        };
        self.cursor = Some(match self.cursor {
            Some(cursor) => cursor.with_count(cursor.count() + crafted.count()),
            None => crafted,
        });
    }

    /// Close and return the cursor and every crafting cell to the inventory.
    /// Anything that still does not fit stays in the cell or on the cursor, so
    /// a full inventory cannot delete items.
    pub fn close(&mut self, inventory: &mut Inventory) {
        self.open = false;
        for row in 0..CRAFT_TABLE_SIZE {
            for col in 0..CRAFT_TABLE_SIZE {
                let Some(stack) = self.grid.get(row, col) else {
                    continue;
                };
                let left = inventory.add(stack);
                self.grid
                    .set(row, col, (left > 0).then(|| stack.with_count(left)));
            }
        }
        if let Some(cursor) = self.cursor {
            let left = inventory.add(cursor);
            self.cursor = (left > 0).then(|| cursor.with_count(left));
        }
    }
}

/// Draw the dimmed screen, panel, every slot and the carried stack.
pub fn draw_inventory(
    out: &mut Overlay,
    screen: (f32, f32),
    layout: &InventoryLayout,
    state: &InventoryScreen,
    inventory: &Inventory,
) {
    out.rect(screen, 0.0, 0.0, screen.0, screen.1, [0, 0, 0, 185]);
    out.rect(
        screen,
        layout.panel[0],
        layout.panel[1],
        layout.panel[2],
        layout.panel[3],
        [34, 35, 44, 248],
    );
    out.rect(
        screen,
        layout.panel[0],
        layout.panel[1],
        layout.panel[2],
        layout.panel[1] + 2.0,
        [150, 160, 180, 190],
    );

    for rect in &layout.slots {
        let selected = state.cursor.is_some() && rect.target == SlotTarget::Close;
        out.rect(
            screen,
            rect.x0,
            rect.y0,
            rect.x1,
            rect.y1,
            if selected {
                [70, 70, 82, 245]
            } else {
                [20, 20, 27, 230]
            },
        );
        let border = if rect.target == SlotTarget::Output {
            [120, 200, 140, 210]
        } else {
            [90, 92, 108, 170]
        };
        out.rect(screen, rect.x0, rect.y0, rect.x1, rect.y0 + 1.5, border);
        out.rect(screen, rect.x0, rect.y1 - 1.5, rect.x1, rect.y1, border);
        out.rect(screen, rect.x0, rect.y0, rect.x0 + 1.5, rect.y1, border);
        out.rect(screen, rect.x1 - 1.5, rect.y0, rect.x1, rect.y1, border);

        let stack = match rect.target {
            SlotTarget::Inventory(slot) => inventory.get(slot),
            SlotTarget::Craft(row, col) => state.grid.get(row, col),
            SlotTarget::Output => state.result(),
            SlotTarget::Close => None,
        };
        if rect.target == SlotTarget::Close {
            let cx = (rect.x0 + rect.x1) * 0.5;
            let cy = (rect.y0 + rect.y1) * 0.5;
            let r = (rect.x1 - rect.x0) * 0.25;
            let t = 2.0;
            out.rect(
                screen,
                cx - r,
                cy - t * 0.5,
                cx + r,
                cy + t * 0.5,
                [220, 220, 230, 230],
            );
            out.rect(
                screen,
                cx - t * 0.5,
                cy - r,
                cx + t * 0.5,
                cy + r,
                [220, 220, 230, 230],
            );
        } else if let Some(stack) = stack {
            draw_stack(out, screen, rect, stack);
        }
    }

    if let Some(cursor) = state.cursor {
        let size = (layout.panel[2] - layout.panel[0]) * 0.08;
        let rect = SlotRect {
            target: SlotTarget::Output,
            x0: state.pointer.0 - size * 0.5,
            y0: state.pointer.1 - size * 0.5,
            x1: state.pointer.0 + size * 0.5,
            y1: state.pointer.1 + size * 0.5,
        };
        draw_stack(out, screen, &rect, cursor);
    }
}

fn draw_stack(out: &mut Overlay, screen: (f32, f32), rect: &SlotRect, stack: ItemStack) {
    let inset = ((rect.x1 - rect.x0) * 0.18).max(1.0);
    let color = item_color(stack);
    out.rect(
        screen,
        rect.x0 + inset,
        rect.y0 + inset,
        rect.x1 - inset,
        rect.y1 - inset,
        color,
    );
    if stack.count() > 1 {
        let h = ((rect.y1 - rect.y0) * 0.26).max(7.0);
        out.number(
            screen,
            rect.x0 + 2.0,
            rect.y1 - h - 1.0,
            h,
            u32::from(stack.count()),
            [255, 255, 255, 245],
        );
    }
    if stack.max_damage() > 0 {
        let max = f32::from(stack.max_damage()).max(1.0);
        let left = 1.0 - (f32::from(stack.damage()) / max).clamp(0.0, 1.0);
        let y = rect.y1 - 3.0;
        out.rect(
            screen,
            rect.x0 + 2.0,
            y,
            rect.x1 - 2.0,
            y + 2.0,
            [40, 20, 20, 220],
        );
        if left > 0.0 {
            out.rect(
                screen,
                rect.x0 + 2.0,
                y,
                rect.x0 + 2.0 + (rect.x1 - rect.x0 - 4.0) * left,
                y + 2.0,
                [80, 200, 90, 230],
            );
        }
    }
}

/// The block a stack would place, or `None` for a non-block item.
pub fn stack_block(stack: ItemStack) -> Option<Block> {
    rscraft_items::BlockState::from_stack(stack).map(|state| Block::from_raw(state.raw()))
}

/// `ItemId` of a crafting-table block, for the "is a table in reach" check.
pub const CRAFTING_TABLE_ID: ItemId = ItemId::CRAFTING_TABLE;

#[cfg(test)]
mod tests {
    use super::*;

    fn open2() -> (InventoryScreen, InventoryLayout, Inventory) {
        let mut screen = InventoryScreen::default();
        screen.open(2);
        let layout = InventoryLayout::new(1280.0, 720.0, 2);
        (screen, layout, Inventory::new())
    }

    fn tap_centre(
        screen: &mut InventoryScreen,
        layout: &InventoryLayout,
        target: SlotTarget,
        inventory: &mut Inventory,
    ) {
        let rect = layout.rect_of(target).expect("target exists");
        screen.tap(rect.centre(), layout, inventory);
    }

    #[test]
    fn the_layout_has_the_right_number_of_crafting_cells() {
        let two = InventoryLayout::new(1280.0, 720.0, 2);
        assert_eq!(
            two.slots
                .iter()
                .filter(|r| matches!(r.target, SlotTarget::Craft(..)))
                .count(),
            4
        );
        let three = InventoryLayout::new(1280.0, 720.0, 3);
        assert_eq!(
            three
                .slots
                .iter()
                .filter(|r| matches!(r.target, SlotTarget::Craft(..)))
                .count(),
            9
        );
        for slot in 0..36 {
            assert!(three.rect_of(SlotTarget::Inventory(slot)).is_some());
        }
        assert!(three.rect_of(SlotTarget::Output).is_some());
        assert!(three.rect_of(SlotTarget::Close).is_some());
    }

    #[test]
    fn a_tap_hits_exactly_one_slot_and_the_close_button() {
        let layout = InventoryLayout::new(1280.0, 720.0, 2);
        for rect in &layout.slots {
            assert_eq!(layout.slot_at(rect.centre()), Some(rect.target));
        }
        assert_eq!(layout.slot_at((0.0, 0.0)), None);
        assert!(layout.panel[2] <= layout.width + 1.0);
        assert!(layout.panel[3] <= layout.height + 1.0);
    }

    #[test]
    fn tap_pick_up_and_deposit_moves_a_whole_stack() {
        let (mut screen, layout, mut inventory) = open2();
        inventory.set(3, Some(ItemStack::new(ItemId::STONE, 12)));
        tap_centre(
            &mut screen,
            &layout,
            SlotTarget::Inventory(3),
            &mut inventory,
        );
        assert_eq!(screen.cursor, Some(ItemStack::new(ItemId::STONE, 12)));
        assert_eq!(inventory.get(3), None);
        tap_centre(
            &mut screen,
            &layout,
            SlotTarget::Inventory(4),
            &mut inventory,
        );
        assert_eq!(screen.cursor, None);
        assert_eq!(inventory.get(4), Some(ItemStack::new(ItemId::STONE, 12)));
    }

    #[test]
    fn tapping_a_crafting_cell_picks_it_back_up() {
        let (mut screen, layout, mut inventory) = open2();
        screen
            .grid
            .set(0, 0, Some(ItemStack::new(ItemId::PLANKS, 1)));
        tap_centre(
            &mut screen,
            &layout,
            SlotTarget::Craft(0, 0),
            &mut inventory,
        );
        assert_eq!(screen.cursor, Some(ItemStack::new(ItemId::PLANKS, 1)));
        assert_eq!(screen.grid.get(0, 0), None);
        tap_centre(
            &mut screen,
            &layout,
            SlotTarget::Craft(1, 1),
            &mut inventory,
        );
        assert_eq!(
            screen.grid.get(1, 1),
            Some(ItemStack::new(ItemId::PLANKS, 1))
        );
    }

    #[test]
    fn a_two_by_two_grid_crafts_through_taps() {
        let (mut screen, layout, mut inventory) = open2();
        inventory.set(0, Some(ItemStack::new(ItemId::PLANKS, 4)));
        tap_centre(
            &mut screen,
            &layout,
            SlotTarget::Inventory(0),
            &mut inventory,
        );
        for (row, col) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
            tap_centre(
                &mut screen,
                &layout,
                SlotTarget::Craft(row, col),
                &mut inventory,
            );
        }
        assert!(screen.grid.get(0, 0).is_some());
        tap_centre(&mut screen, &layout, SlotTarget::Output, &mut inventory);
        assert_eq!(
            screen.cursor,
            Some(ItemStack::new(ItemId::CRAFTING_TABLE, 1))
        );
        assert!(screen.grid.is_empty());
        tap_centre(
            &mut screen,
            &layout,
            SlotTarget::Inventory(5),
            &mut inventory,
        );
        assert_eq!(
            inventory.get(5),
            Some(ItemStack::new(ItemId::CRAFTING_TABLE, 1))
        );
    }

    #[test]
    fn a_three_by_three_grid_crafts_a_pickaxe_and_two_by_two_does_not() {
        let mut screen = InventoryScreen::default();
        screen.open(3);
        screen
            .grid
            .set(0, 0, Some(ItemStack::new(ItemId::COBBLESTONE, 1)));
        screen
            .grid
            .set(0, 1, Some(ItemStack::new(ItemId::COBBLESTONE, 1)));
        screen
            .grid
            .set(0, 2, Some(ItemStack::new(ItemId::COBBLESTONE, 1)));
        screen
            .grid
            .set(1, 1, Some(ItemStack::new(ItemId::STICK, 1)));
        screen
            .grid
            .set(2, 1, Some(ItemStack::new(ItemId::STICK, 1)));
        assert_eq!(
            screen.result(),
            Some(ItemStack::new(ItemId::STONE_PICKAXE, 1))
        );
        screen.craft_size = 2;
        assert_eq!(screen.result(), None);
        screen.craft_size = 3;
        screen.tap_output();
        assert_eq!(
            screen.cursor,
            Some(ItemStack::new(ItemId::STONE_PICKAXE, 1))
        );
        assert!(screen.grid.is_empty());
    }

    #[test]
    fn closing_returns_the_cursor_and_grid_to_the_inventory() {
        let (mut screen, layout, mut inventory) = open2();
        inventory.set(0, Some(ItemStack::new(ItemId::STONE, 5)));
        tap_centre(
            &mut screen,
            &layout,
            SlotTarget::Inventory(0),
            &mut inventory,
        );
        tap_centre(
            &mut screen,
            &layout,
            SlotTarget::Craft(0, 0),
            &mut inventory,
        );
        // Four remain on the cursor and one is in the grid cell.
        assert_eq!(screen.cursor, Some(ItemStack::new(ItemId::STONE, 4)));
        assert_eq!(
            screen.grid.get(0, 0),
            Some(ItemStack::new(ItemId::STONE, 1))
        );
        screen.close(&mut inventory);
        assert!(!screen.open);
        assert_eq!(screen.cursor, None);
        assert_eq!(inventory.count(ItemId::STONE), 5);
    }

    #[test]
    fn the_output_stack_can_be_merged_repeatedly_but_a_full_cursor_stops() {
        let (mut screen, _layout, mut inventory) = open2();
        screen.cursor = Some(ItemStack::new(ItemId::CRAFTING_TABLE, 64));
        screen
            .grid
            .set(0, 0, Some(ItemStack::new(ItemId::PLANKS, 1)));
        screen
            .grid
            .set(0, 1, Some(ItemStack::new(ItemId::PLANKS, 1)));
        screen
            .grid
            .set(1, 0, Some(ItemStack::new(ItemId::PLANKS, 1)));
        screen
            .grid
            .set(1, 1, Some(ItemStack::new(ItemId::PLANKS, 1)));
        screen.tap_output();
        assert_eq!(
            screen.cursor,
            Some(ItemStack::new(ItemId::CRAFTING_TABLE, 64))
        );
        assert!(screen.grid.get(0, 0).is_some(), "no craft at a full stack");

        screen.cursor = Some(ItemStack::new(ItemId::CRAFTING_TABLE, 63));
        screen.tap_output();
        assert_eq!(
            screen.cursor,
            Some(ItemStack::new(ItemId::CRAFTING_TABLE, 64))
        );
        assert!(screen.grid.is_empty());
        let _ = &mut inventory;
    }

    #[test]
    fn stack_block_keeps_granite_metadata() {
        let granite = ItemStack::with_meta(ItemId::STONE, 1, 1);
        assert_eq!(stack_block(granite), Some(Block::new(1, 1)));
        assert_eq!(stack_block(ItemStack::new(ItemId::STICK, 1)), None);
    }
}
