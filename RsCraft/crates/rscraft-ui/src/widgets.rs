//! Buttons, sliders and scrollable lists, plus their touch hit-testing.
//!
//! Everything here is pure layout: no GPU, no window. A screen asks a widget to
//! draw into a [`DrawList`] and records its [`Rect`]; the same rect answers
//! touches later.

use crate::draw::{Color, DrawList};
use crate::font::Font;
use crate::texture::{TextureId, TextureSet};
use crate::theme;

/// A logical-pixel rectangle, top-left origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(self, p: (f32, f32)) -> bool {
        p.0 >= self.x && p.0 < self.x + self.w && p.1 >= self.y && p.1 < self.y + self.h
    }

    pub fn center(self) -> (f32, f32) {
        (self.x + self.w * 0.5, self.y + self.h * 0.5)
    }

    pub fn inset(self, dx: f32, dy: f32) -> Self {
        Self::new(
            self.x + dx,
            self.y + dy,
            (self.w - dx * 2.0).max(0.0),
            (self.h - dy * 2.0).max(0.0),
        )
    }

    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }
}

/// The visual state of a button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonState {
    Normal,
    Hovered,
    Disabled,
}

impl ButtonState {
    /// Pick a state from pointer and enabled flags.
    pub fn for_pointer(rect: Rect, pointer: (f32, f32), enabled: bool) -> Self {
        if !enabled {
            Self::Disabled
        } else if rect.contains(pointer) {
            Self::Hovered
        } else {
            Self::Normal
        }
    }
}

/// Source rectangles in `gui/widgets.png` (1.8.9 layout).
const BUTTON_NORMAL: [f32; 4] = [0.0, 66.0, 200.0, 20.0];
const BUTTON_HOVER: [f32; 4] = [0.0, 86.0, 200.0, 20.0];
const BUTTON_DISABLED: [f32; 4] = [0.0, 46.0, 200.0, 20.0];

fn stretch_quad(list: &mut DrawList, set: &TextureSet, tex: TextureId, src: [f32; 4], rect: Rect) {
    let Some(texture) = set.get(tex) else {
        return;
    };
    let (tw, th) = (texture.width.max(1) as f32, texture.height.max(1) as f32);
    list.quad(
        tex,
        rect.x,
        rect.y,
        rect.w,
        rect.h,
        [
            src[0] / tw,
            src[1] / th,
            (src[0] + src[2]) / tw,
            (src[1] + src[3]) / th,
        ],
        Color::WHITE,
    );
}

/// Draw a button using the jar's `widgets.png`, or a flat bevel when missing.
pub fn draw_button(
    list: &mut DrawList,
    set: &TextureSet,
    rect: Rect,
    label: &str,
    state: ButtonState,
) {
    let fill = match state {
        ButtonState::Disabled => theme::BUTTON_DISABLED,
        ButtonState::Hovered => theme::BUTTON_HOVER,
        ButtonState::Normal => theme::BUTTON,
    };
    if let Some(tex) = set.widgets {
        let src = match state {
            ButtonState::Disabled => BUTTON_DISABLED,
            ButtonState::Hovered => BUTTON_HOVER,
            ButtonState::Normal => BUTTON_NORMAL,
        };
        stretch_quad(list, set, tex, src, rect);
        if state == ButtonState::Disabled {
            theme::flat_button(list, (rect.x, rect.y, rect.w, rect.h), fill.scaled(0.8));
        }
    } else {
        theme::flat_button(list, (rect.x, rect.y, rect.w, rect.h), fill);
    }
    let color = match state {
        ButtonState::Disabled => theme::TEXT_DISABLED,
        ButtonState::Hovered => theme::TEXT_HOVER,
        ButtonState::Normal => theme::TEXT,
    };
    let label = set.font.ellipsize(label, rect.w - 8.0, 1.0);
    centered_text(list, &set.font, rect, &label, color);
}

/// Draw a 1.8-style slider: dark track, label, and the knob at `value` (0..=1).
pub fn draw_slider(
    list: &mut DrawList,
    set: &TextureSet,
    rect: Rect,
    label: &str,
    value: f32,
    state: ButtonState,
) {
    let fill = if state == ButtonState::Hovered {
        theme::BUTTON_HOVER.scaled(0.7)
    } else {
        Color::rgb(0x2A, 0x2A, 0x2A)
    };
    theme::flat_button(list, (rect.x, rect.y, rect.w, rect.h), fill);
    let color = if state == ButtonState::Hovered {
        theme::TEXT_HOVER
    } else {
        theme::TEXT
    };
    // The knob is part of the track; the label is drawn after it, on top, so
    // the handle never hides a glyph.
    let knob_x = rect.x + 2.0 + (value.clamp(0.0, 1.0)) * (rect.w - 8.0);
    list.rect(knob_x, rect.y + 1.0, 4.0, rect.h - 2.0, theme::BUTTON_LIGHT);
    list.rect(knob_x, rect.y + 1.0, 1.0, rect.h - 2.0, Color::WHITE);
    let label = set.font.ellipsize(label, rect.w - 10.0, 1.0);
    centered_text(list, &set.font, rect, &label, color);
}

/// Text centred in `rect`, with the usual 1px drop shadow.
pub fn centered_text(list: &mut DrawList, font: &Font, rect: Rect, text: &str, color: Color) {
    let width = font.width(text, 1.0);
    let x = rect.x + (rect.w - width) * 0.5;
    let y = rect.y + (rect.h - font.line_height()) * 0.5 + 1.0;
    list.text(x, y, text, color);
}

/// Left-aligned text with a scroll offset.
pub fn left_text(list: &mut DrawList, x: f32, y: f32, text: &str, color: Color) {
    list.text(x, y, text, color);
}

/// One row in a scrollable list.
#[derive(Clone, Debug, PartialEq)]
pub struct ListRow {
    pub title: String,
    pub subtitle: Option<String>,
    pub right: Option<String>,
    /// Item icon or world thumbnail, drawn at 16x16 (row 20) or 32x32 (row 36).
    pub icon: Option<TextureId>,
    /// Solid colour used when `icon` is missing.
    pub icon_color: Color,
    /// Server ping in 0..=5 bars, drawn on the right when set.
    pub ping: Option<u8>,
}

impl ListRow {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            subtitle: None,
            right: None,
            icon: None,
            icon_color: Color::rgb(0x6A, 0x8A, 0x4A),
            ping: None,
        }
    }
}

/// A vertical list with a scrollbar and selection, shared by every list screen.
#[derive(Clone, Debug, PartialEq)]
pub struct ListWidget {
    pub rect: Rect,
    pub row_height: f32,
    pub rows: Vec<ListRow>,
    pub scroll: f32,
    pub selected: Option<usize>,
    /// Show the right-hand scrollbar.
    pub scrollbar: bool,
}

impl ListWidget {
    pub fn new(rect: Rect, row_height: f32, rows: Vec<ListRow>) -> Self {
        Self {
            rect,
            row_height,
            rows,
            scroll: 0.0,
            selected: None,
            scrollbar: true,
        }
    }

    pub fn content_height(&self) -> f32 {
        self.rows.len() as f32 * self.row_height
    }

    pub fn max_scroll(&self) -> f32 {
        (self.content_height() - self.rect.h).max(0.0)
    }

    pub fn clamp_scroll(&mut self) {
        self.scroll = self.scroll.clamp(0.0, self.max_scroll());
    }

    pub fn scroll_by(&mut self, delta: f32) {
        self.scroll += delta;
        self.clamp_scroll();
    }

    /// Row index under a logical pointer, clipped to the panel.
    pub fn hit(&self, p: (f32, f32)) -> Option<usize> {
        if !self.rect.contains(p) {
            return None;
        }
        let local = p.1 - self.rect.y + self.scroll;
        let index = (local / self.row_height).floor() as usize;
        (index < self.rows.len()).then_some(index)
    }

    /// The rect of a row in logical coordinates, even when partially scrolled.
    pub fn row_rect(&self, index: usize) -> Option<Rect> {
        if index >= self.rows.len() {
            return None;
        }
        let y = self.rect.y + index as f32 * self.row_height - self.scroll;
        Some(Rect::new(self.rect.x, y, self.rect.w, self.row_height))
    }

    /// Rows intersecting the panel.
    pub fn visible_range(&self) -> std::ops::Range<usize> {
        if self.rows.is_empty() {
            return 0..0;
        }
        let first = (self.scroll / self.row_height).floor() as usize;
        let last = ((self.scroll + self.rect.h) / self.row_height).ceil() as usize;
        first..last.min(self.rows.len())
    }

    /// Scrollbar geometry, or `None` when the content fits.
    pub fn thumb(&self) -> Option<Rect> {
        if !self.scrollbar || self.max_scroll() <= 0.0 {
            return None;
        }
        let track = self.track();
        let frac = (self.rect.h / self.content_height()).clamp(0.1, 1.0);
        let thumb_h = (track.h * frac).max(10.0);
        let t = self.scroll / self.max_scroll();
        let y = track.y + (track.h - thumb_h) * t;
        Some(Rect::new(track.x, y, track.w, thumb_h))
    }

    pub fn track(&self) -> Rect {
        Rect::new(
            self.rect.right() - 8.0,
            self.rect.y + 1.0,
            6.0,
            self.rect.h - 2.0,
        )
    }

    /// Move the scroll so the thumb lands under `pointer_y`.
    pub fn drag_scrollbar(&mut self, pointer_y: f32) {
        let Some(thumb) = self.thumb() else {
            return;
        };
        let track = self.track();
        let span = (track.h - thumb.h).max(1.0);
        let t = ((pointer_y - track.y - thumb.h * 0.5) / span).clamp(0.0, 1.0);
        self.scroll = t * self.max_scroll();
    }

    /// Scroll so `index` is fully visible.
    pub fn reveal(&mut self, index: usize) {
        let top = index as f32 * self.row_height;
        if top < self.scroll {
            self.scroll = top;
        } else if top + self.row_height > self.scroll + self.rect.h {
            self.scroll = top + self.row_height - self.rect.h;
        }
        self.clamp_scroll();
    }

    /// Draw the panel, rows, selection and scrollbar.
    pub fn draw(&self, list: &mut DrawList, set: &TextureSet, pointer: (f32, f32)) {
        list.rect(
            self.rect.x,
            self.rect.y,
            self.rect.w,
            self.rect.h,
            theme::PANEL,
        );
        list.rect(
            self.rect.x,
            self.rect.y,
            self.rect.w,
            1.0,
            theme::PANEL_BORDER,
        );
        list.rect(
            self.rect.x,
            self.rect.bottom() - 1.0,
            self.rect.w,
            1.0,
            theme::PANEL_BORDER,
        );
        let hover = self.hit(pointer);
        for index in self.visible_range() {
            let Some(rect) = self.row_rect(index) else {
                continue;
            };
            if rect.bottom() < self.rect.y || rect.y > self.rect.bottom() {
                continue;
            }
            if self.selected == Some(index) {
                list.rect(
                    rect.x,
                    rect.y,
                    rect.w,
                    rect.h,
                    Color::rgba(255, 255, 255, 28),
                );
                list.rect(rect.x, rect.y, rect.w, 1.0, theme::SELECTED);
                list.rect(rect.x, rect.bottom() - 1.0, rect.w, 1.0, theme::SELECTED);
                list.rect(rect.x, rect.y, 1.0, rect.h, theme::SELECTED);
                list.rect(rect.right() - 1.0, rect.y, 1.0, rect.h, theme::SELECTED);
            } else if hover == Some(index) {
                list.rect(rect.x, rect.y, rect.w, rect.h, theme::LIST_HOVER);
            }
            self.draw_row(list, set, index, rect);
            if index + 1 < self.rows.len() {
                list.rect(
                    rect.x + 2.0,
                    rect.bottom() - 1.0,
                    rect.w - 4.0,
                    1.0,
                    Color::rgba(255, 255, 255, 12),
                );
            }
        }
        // Fade the top and bottom edges like 1.8's lists.
        list.rect(
            self.rect.x + 1.0,
            self.rect.y + 1.0,
            self.rect.w - 2.0,
            3.0,
            Color::rgba(0, 0, 0, 90),
        );
        list.rect(
            self.rect.x + 1.0,
            self.rect.bottom() - 4.0,
            self.rect.w - 2.0,
            3.0,
            Color::rgba(0, 0, 0, 90),
        );
        if let Some(thumb) = self.thumb() {
            list.rect(
                self.track().x,
                self.track().y,
                self.track().w,
                self.track().h,
                Color::rgba(0, 0, 0, 120),
            );
            list.rect(
                thumb.x,
                thumb.y,
                thumb.w,
                thumb.h,
                Color::rgba(200, 200, 200, 220),
            );
        }
    }

    fn draw_row(&self, list: &mut DrawList, set: &TextureSet, index: usize, rect: Rect) {
        let row = &self.rows[index];
        let icon_size = if self.row_height >= 30.0 { 32.0 } else { 16.0 };
        let mut text_x = rect.x + 4.0;
        if self.row_height >= 30.0 {
            if let Some(icon) = row.icon {
                if let Some(texture) = set.get(icon) {
                    let _ = texture;
                    list.quad(
                        icon,
                        rect.x + 3.0,
                        rect.y + 2.0,
                        icon_size,
                        icon_size,
                        [0.0, 0.0, 1.0, 1.0],
                        Color::WHITE,
                    );
                }
            } else {
                list.rect(
                    rect.x + 3.0,
                    rect.y + 2.0,
                    icon_size,
                    icon_size,
                    row.icon_color,
                );
                list.rect(
                    rect.x + 3.0,
                    rect.y + 2.0,
                    icon_size,
                    1.0,
                    Color::rgba(255, 255, 255, 80),
                );
            }
            text_x = rect.x + icon_size + 7.0;
        } else if let Some(icon) = row.icon {
            list.quad(
                icon,
                rect.x + 3.0,
                rect.y + 2.0,
                16.0,
                16.0,
                [0.0, 0.0, 1.0, 1.0],
                Color::WHITE,
            );
            text_x = rect.x + 22.0;
        }

        let mut right_edge = rect.right() - 5.0;
        if let Some(right) = &row.right {
            let width = set.font.width(right, 1.0);
            list.text(
                rect.right() - width - 5.0,
                rect.y + 3.0,
                right,
                theme::TEXT_GRAY,
            );
            right_edge -= width + 4.0;
        }
        if let Some(ping) = row.ping {
            let bars = ping.min(5) as usize;
            for i in 0..5 {
                let h = 2.0 + i as f32;
                let color = if i < bars {
                    Color::rgb(0x55, 0xC8, 0x55)
                } else {
                    Color::rgb(0x50, 0x50, 0x50)
                };
                list.rect(
                    right_edge - 12.0 + i as f32 * 2.0,
                    rect.y + 10.0 - h,
                    1.5,
                    h,
                    color,
                );
            }
        }
        match &row.subtitle {
            Some(subtitle) => {
                list.text(text_x, rect.y + 3.0, &row.title, theme::TEXT);
                let subtitle = set
                    .font
                    .ellipsize(subtitle, rect.right() - text_x - 12.0, 1.0);
                list.text(text_x, rect.y + 14.0, &subtitle, theme::TEXT_GRAY);
            }
            None => {
                let title = set
                    .font
                    .ellipsize(&row.title, rect.right() - text_x - 10.0, 1.0);
                let y = rect.y + (rect.h - set.font.line_height()) * 0.5 + 1.0;
                list.text(text_x, y, &title, theme::TEXT);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(rows: usize) -> ListWidget {
        let mut widget = ListWidget::new(Rect::new(10.0, 20.0, 200.0, 60.0), 20.0, Vec::new());
        widget.rows = (0..rows)
            .map(|i| ListRow::new(format!("row {i}")))
            .collect();
        widget
    }

    #[test]
    fn button_hit_testing_matches_the_drawn_rect() {
        let rect = Rect::new(10.0, 10.0, 100.0, 20.0);
        assert!(rect.contains((10.0, 10.0)));
        assert!(rect.contains((109.9, 29.9)));
        assert!(!rect.contains((110.0, 30.0)));
        assert!(!rect.contains((9.0, 20.0)));
        assert_eq!(
            ButtonState::for_pointer(rect, (20.0, 20.0), true),
            ButtonState::Hovered
        );
        assert_eq!(
            ButtonState::for_pointer(rect, (20.0, 20.0), false),
            ButtonState::Disabled
        );
    }

    #[test]
    fn rows_map_to_pointer_positions_after_scrolling() {
        let mut widget = list(10);
        assert_eq!(widget.max_scroll(), 140.0);
        assert_eq!(widget.hit((15.0, 25.0)), Some(0));
        assert_eq!(widget.hit((15.0, 45.0)), Some(1));
        assert_eq!(widget.hit((15.0, 90.0)), None, "below the panel");
        widget.scroll = 20.0;
        assert_eq!(widget.hit((15.0, 25.0)), Some(1));
        widget.scroll = 1000.0;
        widget.clamp_scroll();
        assert_eq!(widget.scroll, 140.0);
    }

    #[test]
    fn visible_rows_cover_only_the_panel() {
        let mut widget = list(10);
        assert_eq!(widget.visible_range(), 0..3);
        widget.scroll = 25.0;
        assert_eq!(widget.visible_range(), 1..5);
    }

    #[test]
    fn a_short_list_has_no_scrollbar() {
        let widget = list(2);
        assert_eq!(widget.max_scroll(), 0.0);
        assert!(widget.thumb().is_none());
    }

    #[test]
    fn dragging_the_scrollbar_reaches_both_ends() {
        let mut widget = list(10);
        widget.drag_scrollbar(widget.track().y);
        assert_eq!(widget.scroll, 0.0);
        widget.drag_scrollbar(widget.track().bottom() + 100.0);
        assert_eq!(widget.scroll, widget.max_scroll());
    }

    #[test]
    fn revealing_a_row_scrolls_it_into_view() {
        let mut widget = list(10);
        widget.reveal(7);
        assert!(widget.scroll > 0.0);
        assert!(widget.row_rect(7).unwrap().bottom() <= widget.rect.bottom() + 0.01);
    }
}

/// A scroll offset with touch inertia, shared by scrollable screens.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollArea {
    pub offset: f32,
    pub velocity: f32,
    pub dragging: bool,
}

impl ScrollArea {
    pub fn max(content_height: f32, viewport_height: f32) -> f32 {
        (content_height - viewport_height).max(0.0)
    }

    pub fn clamp(&mut self, max: f32) {
        self.offset = self.offset.clamp(0.0, max);
        if self.offset <= 0.0 && self.velocity < 0.0 {
            self.velocity = 0.0;
        }
        if self.offset >= max && self.velocity > 0.0 {
            self.velocity = 0.0;
        }
    }

    pub fn scroll_by(&mut self, delta: f32, max: f32) {
        self.offset += delta;
        self.velocity = 0.0;
        self.clamp(max);
    }

    pub fn begin_drag(&mut self) {
        self.dragging = true;
        self.velocity = 0.0;
    }

    /// Finger moved `dy` logical pixels; scrolling follows the finger.
    pub fn drag_by(&mut self, dy: f32, max: f32) {
        self.offset -= dy;
        self.velocity = -dy * 30.0;
        self.clamp(max);
    }

    pub fn end_drag(&mut self) {
        self.dragging = false;
    }

    /// Apply inertia after the finger lifts. Returns true while moving.
    pub fn tick(&mut self, dt: f32, max: f32) -> bool {
        if self.dragging || self.velocity == 0.0 {
            return false;
        }
        self.offset += self.velocity * dt;
        self.velocity *= 0.85f32.powf((dt * 60.0).clamp(0.0, 4.0));
        if self.velocity.abs() < 2.0 {
            self.velocity = 0.0;
        }
        self.clamp(max);
        self.velocity != 0.0
    }
}

/// Distinguishes a tap from a touch drag using a pixel threshold.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TapDrag {
    start: (f32, f32),
    last: (f32, f32),
    moved: f32,
    active: bool,
}

impl TapDrag {
    pub fn down(&mut self, p: (f32, f32)) {
        self.start = p;
        self.last = p;
        self.moved = 0.0;
        self.active = true;
    }

    /// Feed a moved pointer; returns the delta since the last call.
    pub fn moved(&mut self, p: (f32, f32)) -> (f32, f32) {
        let delta = (p.0 - self.last.0, p.1 - self.last.1);
        self.last = p;
        self.moved += (delta.0 * delta.0 + delta.1 * delta.1).sqrt();
        delta
    }

    pub fn is_drag(&self) -> bool {
        self.active && self.moved > 8.0
    }

    /// Finish the gesture; true when it was a tap (under the threshold).
    pub fn up(&mut self) -> bool {
        let tap = self.active && self.moved <= 8.0;
        self.active = false;
        tap
    }
}

/// One hotbar slot's contents.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemIcon {
    pub texture: Option<TextureId>,
    /// Solid colour used without a jar texture.
    pub color: Color,
    pub count: Option<u32>,
    /// 0..=1 remaining durability; `None` hides the bar.
    pub durability: Option<f32>,
}

impl ItemIcon {
    pub fn colored(color: Color, count: Option<u32>) -> Self {
        Self {
            texture: None,
            color,
            count,
            durability: None,
        }
    }
}

/// The 9-slot hotbar, drawn from `widgets.png` when available.
#[derive(Clone, Debug, PartialEq)]
pub struct Hotbar {
    pub rect: Rect,
    pub items: [Option<ItemIcon>; 9],
    pub selected: usize,
}

impl Hotbar {
    pub fn new(rect: Rect) -> Self {
        Self {
            rect,
            items: [None; 9],
            selected: 0,
        }
    }

    /// Centered at the bottom of a `w` x `h` logical screen. This is 1.8's
    /// `width / 2 - 91, height - 22`, so the strip sits flush with the bottom.
    pub fn at_bottom(w: f32, h: f32) -> Self {
        Self::new(Rect::new((w - 182.0) * 0.5, h - 22.0, 182.0, 22.0))
    }

    pub fn slot_rect(&self, index: usize) -> Rect {
        Rect::new(
            self.rect.x + 3.0 + index as f32 * 20.0,
            self.rect.y + 3.0,
            20.0,
            20.0,
        )
    }

    /// Slot under a logical pointer, if any.
    pub fn hit(&self, p: (f32, f32)) -> Option<usize> {
        (0..9).find(|i| self.slot_rect(*i).contains(p))
    }

    pub fn draw(&self, list: &mut DrawList, set: &TextureSet) {
        if let Some(tex) = set.widgets {
            if let Some(texture) = set.get(tex) {
                let (tw, th) = (texture.width as f32, texture.height as f32);
                list.quad(
                    tex,
                    self.rect.x,
                    self.rect.y,
                    self.rect.w,
                    self.rect.h,
                    [0.0, 0.0, 182.0 / tw, 22.0 / th],
                    Color::WHITE,
                );
                if self.selected < 9 {
                    // 1.8 draws the 24x24 selector at the item's -1,-1.
                    let hotbar_slot = self.slot_rect(self.selected);
                    list.quad(
                        tex,
                        hotbar_slot.x - 1.0,
                        hotbar_slot.y - 1.0,
                        24.0,
                        24.0,
                        [0.0, 22.0 / th, 24.0 / tw, 46.0 / th],
                        Color::WHITE,
                    );
                }
            }
        } else {
            list.rect(
                self.rect.x,
                self.rect.y,
                self.rect.w,
                self.rect.h,
                Color::rgba(0, 0, 0, 160),
            );
            list.rect(
                self.rect.x,
                self.rect.y,
                self.rect.w,
                1.0,
                Color::rgb(90, 90, 90),
            );
        }
        for (index, item) in self.items.iter().enumerate() {
            let Some(item) = item else { continue };
            let slot = self.slot_rect(index);
            if set.widgets.is_none() {
                list.rect(slot.x, slot.y, slot.w, slot.h, theme::SLOT);
                list.rect(slot.x, slot.y, slot.w, 1.0, theme::SLOT_BORDER);
            }
            // Items are 16x16 at the slot's top-left; the hotbar, item and
            // font all use the one integer GUI scale, so no item pixel is
            // resampled at a fractional size.
            match item.texture {
                Some(tex) => list.quad(
                    tex,
                    slot.x,
                    slot.y,
                    16.0,
                    16.0,
                    [0.0, 0.0, 1.0, 1.0],
                    Color::WHITE,
                ),
                None => list.rect(slot.x + 1.0, slot.y + 1.0, 14.0, 14.0, item.color),
            }
            if let Some(count) = item.count.filter(|c| *c > 1) {
                // Right-aligned to the item's bottom-right corner, one pixel
                // inside it, with the same shadow the font uses everywhere.
                let text = count.min(999).to_string();
                let width = set.font.width(&text, 1.0);
                list.text(
                    slot.x + 16.0 - width - 1.0,
                    slot.y + 16.0 - 8.0 - 1.0,
                    &text,
                    theme::TEXT,
                );
            }
            if let Some(durability) = item.durability {
                let width = 13.0;
                let filled = width * durability.clamp(0.0, 1.0);
                let hue = Color::rgb(
                    (255.0 * (1.0 - durability)) as u8,
                    (255.0 * durability) as u8,
                    0,
                );
                list.rect(slot.x + 2.0, slot.y + 13.0, width, 2.0, Color::BLACK);
                list.rect(slot.x + 2.0, slot.y + 13.0, filled, 2.0, hue);
            }
        }
    }
}

#[cfg(test)]
mod hotbar_tests {
    use super::*;

    #[test]
    fn slots_hit_test_after_scaling_the_screen() {
        let hotbar = Hotbar::at_bottom(427.0, 240.0);
        assert_eq!(hotbar.rect.x, (427.0 - 182.0) * 0.5);
        assert_eq!(
            hotbar.hit((hotbar.rect.x + 5.0, hotbar.rect.y + 5.0)),
            Some(0)
        );
        let fourth = hotbar.slot_rect(4);
        assert_eq!(hotbar.hit(fourth.center()), Some(4));
        assert_eq!(hotbar.hit((0.0, 0.0)), None);
    }

    #[test]
    fn a_phone_scale_keeps_the_hotbar_centered() {
        let scale = crate::scale::UiScale::fit(2340.0, 1080.0);
        let hotbar = Hotbar::at_bottom(scale.width, scale.height);
        assert!((hotbar.rect.center().0 - scale.width * 0.5).abs() < 0.01);
        assert!(hotbar.rect.bottom() <= scale.height);
    }
}

/// The 18x18 slot art from `inventory.png`, or a flat bevel without the jar.
pub fn draw_slot(list: &mut DrawList, set: &TextureSet, rect: Rect, highlight: bool) {
    let slot_uv = [7.0, 83.0, 18.0, 18.0];
    if let Some(tex) = set.inventory {
        if let Some(texture) = set.get(tex) {
            let (tw, th) = (texture.width as f32, texture.height as f32);
            list.quad(
                tex,
                rect.x,
                rect.y,
                rect.w,
                rect.h,
                [
                    slot_uv[0] / tw,
                    slot_uv[1] / th,
                    (slot_uv[0] + slot_uv[2]) / tw,
                    (slot_uv[1] + slot_uv[3]) / th,
                ],
                Color::WHITE,
            );
        }
    } else {
        list.rect(rect.x, rect.y, rect.w, rect.h, Color::rgb(0x37, 0x37, 0x37));
        list.rect(
            rect.x + 1.0,
            rect.y + 1.0,
            rect.w - 2.0,
            rect.h - 2.0,
            Color::rgb(0x8B, 0x8B, 0x8B),
        );
    }
    if highlight {
        list.rect(
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            Color::rgba(255, 255, 255, 90),
        );
    }
}

/// A stack in an 18x18 slot: 16x16 icon, count at the bottom-right.
pub fn draw_stack(
    list: &mut DrawList,
    set: &TextureSet,
    rect: Rect,
    stack: rscraft_items::stack::ItemStack,
) {
    if let Some(icon) = set.stack_icon(stack) {
        list.quad(
            icon,
            rect.x + 1.0,
            rect.y + 1.0,
            16.0,
            16.0,
            [0.0, 0.0, 1.0, 1.0],
            Color::WHITE,
        );
    } else {
        list.rect(
            rect.x + 2.0,
            rect.y + 2.0,
            14.0,
            14.0,
            Color::rgb(0x7A, 0x6A, 0x4A),
        );
    }
    let count = stack.count();
    if count > 1 {
        let text = count.to_string();
        let width = set.font.width(&text, 1.0);
        list.text(rect.x + 17.0 - width, rect.y + 10.0, text, Color::WHITE);
    }
}

/// Survival HUD values. The caller animates `name_alpha`.
#[derive(Clone, Copy, Debug)]
pub struct Hud {
    pub health: f32,
    pub hunger: f32,
    pub xp: f32,
    pub level: u8,
    pub name_alpha: f32,
    pub show_hunger: bool,
    pub creative: bool,
    /// Seconds the name stays fully opaque before fading.
    pub name_hold: f32,
}

impl Default for Hud {
    fn default() -> Self {
        Self {
            health: 20.0,
            hunger: 20.0,
            xp: 0.45,
            level: 0,
            name_alpha: 1.0,
            show_hunger: true,
            creative: false,
            name_hold: 2.0,
        }
    }
}

impl Hud {
    /// Advance the item-name fade. Call once per frame.
    pub fn tick(&mut self, dt: f32) {
        if self.name_hold > 0.0 {
            self.name_hold = (self.name_hold - dt).max(0.0);
        } else if self.name_alpha > 0.0 {
            self.name_alpha = (self.name_alpha - dt).max(0.0);
        }
    }
}

fn hud_sprite(
    list: &mut DrawList,
    set: &TextureSet,
    src: [f32; 4],
    x: f32,
    y: f32,
    w: f32,
    h: f32,
) {
    let Some(tex) = set.hud_icons else {
        return;
    };
    let Some(texture) = set.get(tex) else {
        return;
    };
    let (tw, th) = (texture.width as f32, texture.height as f32);
    list.quad(
        tex,
        x,
        y,
        w,
        h,
        [
            src[0] / tw,
            src[1] / th,
            (src[0] + src[2]) / tw,
            (src[1] + src[3]) / th,
        ],
        Color::WHITE,
    );
}

/// Draw the survival HUD: crosshair, hotbar, hearts, hunger, XP and the fading
/// selected-item name.
pub fn draw_hud(
    list: &mut DrawList,
    set: &TextureSet,
    w: f32,
    h: f32,
    inventory: &rscraft_items::inventory::Inventory,
    hud: &Hud,
) {
    // Crosshair: two white bars with a one-pixel dark shadow.
    let (cx, cy) = (w * 0.5, h * 0.5);
    list.rect(cx - 4.5, cy - 0.5, 9.0, 1.0, Color::BLACK);
    list.rect(cx - 0.5, cy - 4.5, 1.0, 9.0, Color::BLACK);
    list.rect(cx - 4.0, cy - 0.5, 8.0, 1.0, Color::WHITE);
    list.rect(cx - 0.5, cy - 4.0, 1.0, 8.0, Color::WHITE);

    let mut hotbar = Hotbar::at_bottom(w, h);
    hotbar.selected = inventory.selected_slot() as usize;
    for slot in 0..9 {
        hotbar.items[slot] = inventory.get(slot).map(|stack| {
            let mut icon = ItemIcon::colored(Color::WHITE, Some(u32::from(stack.count())));
            icon.texture = set.stack_icon(stack);
            icon
        });
    }
    hotbar.draw(list, set);

    if hud.creative {
        return;
    }

    let left = (w - 182.0) * 0.5;
    let bar_y = h - 32.0;
    hud_sprite(list, set, [0.0, 64.0, 182.0, 5.0], left, bar_y, 182.0, 5.0);
    let filled = (182.0 * hud.xp.clamp(0.0, 1.0)).max(0.0);
    if filled > 0.0 {
        hud_sprite(list, set, [0.0, 69.0, 182.0, 5.0], left, bar_y, filled, 5.0);
    }
    if hud.level > 0 {
        let text = hud.level.to_string();
        let width = set.font.width(&text, 1.0);
        list.text(
            w * 0.5 - width * 0.5,
            bar_y - 7.0,
            text,
            Color::rgb(0x80, 0xFF, 0x20),
        );
    }

    let hearts = (hud.health / 2.0).ceil() as usize;
    for index in 0..10 {
        let x = left + index as f32 * 8.0;
        let y = h - 39.0;
        hud_sprite(list, set, [16.0, 0.0, 9.0, 9.0], x, y, 9.0, 9.0);
        if index < hearts {
            let half = hud.health < (index as f32 * 2.0 + 2.0);
            let src = if half {
                [61.0, 0.0, 9.0, 9.0]
            } else {
                [52.0, 0.0, 9.0, 9.0]
            };
            hud_sprite(list, set, src, x, y, 9.0, 9.0);
        }
    }

    if hud.show_hunger {
        let start = w * 0.5 + 11.0;
        let shanks = (hud.hunger / 2.0).ceil() as usize;
        for index in 0..10 {
            let x = start + index as f32 * 8.0;
            let y = h - 39.0;
            hud_sprite(list, set, [16.0, 27.0, 9.0, 9.0], x, y, 9.0, 9.0);
            if index < shanks {
                let half = hud.hunger < (index as f32 * 2.0 + 2.0);
                let src = if half {
                    [61.0, 27.0, 9.0, 9.0]
                } else {
                    [52.0, 27.0, 9.0, 9.0]
                };
                hud_sprite(list, set, src, x, y, 9.0, 9.0);
            }
        }
    }

    if hud.name_alpha > 0.01 {
        if let Some(stack) = inventory.held() {
            let name = crate::content::display_name_stack(stack);
            let width = set.font.width(&name, 1.0);
            let alpha = (hud.name_alpha.clamp(0.0, 1.0) * 255.0) as u8;
            list.text(
                w * 0.5 - width * 0.5,
                h - 59.0,
                name,
                Color::rgba(255, 255, 255, alpha),
            );
        }
    }
}

impl ItemIcon {
    pub fn for_stack(set: &TextureSet, stack: rscraft_items::stack::ItemStack) -> Self {
        let mut icon = Self::colored(Color::WHITE, Some(u32::from(stack.count())));
        icon.texture = set.stack_icon(stack);
        icon
    }
}
