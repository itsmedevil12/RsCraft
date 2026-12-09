//! Colours and fallback drawing used by the widgets.

use crate::draw::Color;

pub const TEXT: Color = Color::WHITE;
pub const TEXT_DISABLED: Color = Color::rgb(0xA0, 0xA0, 0xA0);
pub const TEXT_HOVER: Color = Color::rgb(0xFF, 0xFF, 0xA0);
pub const TEXT_GRAY: Color = Color::rgb(0xA0, 0xA0, 0xA0);
pub const TEXT_YELLOW: Color = Color::rgb(0xFF, 0xFF, 0x55);
pub const SHADOW: Color = Color::rgb(0x3F, 0x3F, 0x3F);

pub const BUTTON: Color = Color::rgb(0x6F, 0x6F, 0x6F);
pub const BUTTON_LIGHT: Color = Color::rgb(0xA0, 0xA0, 0xA0);
pub const BUTTON_DARK: Color = Color::rgb(0x37, 0x37, 0x37);
pub const BUTTON_HOVER: Color = Color::rgb(0x7B, 0x7B, 0xA8);
pub const BUTTON_DISABLED: Color = Color::rgb(0x4A, 0x4A, 0x4A);

pub const PANEL: Color = Color::rgba(0, 0, 0, 160);
pub const PANEL_BORDER: Color = Color::rgba(0, 0, 0, 220);
pub const LIST_HOVER: Color = Color::rgba(255, 255, 255, 28);
pub const SELECTED: Color = Color::WHITE;

pub const DIRT: Color = Color::rgb(0x2B, 0x1E, 0x14);
pub const SLOT: Color = Color::rgb(0x37, 0x37, 0x37);
pub const SLOT_BORDER: Color = Color::rgb(0x14, 0x14, 0x14);
pub const SLOT_SELECTED: Color = Color::WHITE;

/// Draw a flat button: fill, 1px light top/left, 1px dark bottom/right.
pub fn flat_button(list: &mut crate::DrawList, rect: (f32, f32, f32, f32), fill: Color) {
    let (x, y, w, h) = rect;
    list.rect(x, y, w, h, BUTTON_DARK);
    list.rect(x, y, w - 1.0, h - 1.0, fill);
    list.rect(x, y, w - 2.0, 1.0, fill.scaled(1.25));
    list.rect(x, y, 1.0, h - 2.0, fill.scaled(1.25));
    list.rect(x, y + h - 1.0, w, 1.0, BUTTON_DARK);
    list.rect(x + w - 1.0, y, 1.0, h, BUTTON_DARK);
}
