//! The touch controls, and the shapes that make them visible.
//!
//! A floating stick on the left half, a look pad on the right half, and four
//! action buttons (jump, sprint, sneak, fly) clustered on the right. Floating
//! because a fixed stick needs to be drawn where the player's thumb already is,
//! which no two hands agree on — but invisible controls are not controls, so
//! [`TouchLayout::overlay`] draws the ring, the travel, the knob and the buttons.

use crate::palette::item_color;
use crate::ui::Overlay;
use rscraft_items::Inventory;

/// How far a finger must travel to reach full deflection, from the surface
/// width.
pub fn stick_radius(width: f32, height: f32) -> f32 {
    (width.min(height) * 0.16).clamp(56.0, 200.0)
}

/// The on-screen action buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchButton {
    Jump,
    Sprint,
    Sneak,
    Fly,
    Break,
    Place,
    /// Open the inventory and crafting screen.
    Craft,
}

impl TouchButton {
    pub const ALL: [Self; 7] = [
        Self::Jump,
        Self::Sprint,
        Self::Sneak,
        Self::Fly,
        Self::Break,
        Self::Place,
        Self::Craft,
    ];

    pub const fn index(self) -> usize {
        match self {
            Self::Jump => 0,
            Self::Sprint => 1,
            Self::Sneak => 2,
            Self::Fly => 3,
            Self::Break => 4,
            Self::Place => 5,
            Self::Craft => 6,
        }
    }
}

/// One button: which action, where its centre is in pixels, and its radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ButtonGeometry {
    pub kind: TouchButton,
    pub cx: f32,
    pub cy: f32,
    pub radius: f32,
}

/// Where the controls sit and how big they are, for one surface size.
#[derive(Clone, Debug, PartialEq)]
pub struct TouchLayout {
    pub width: f32,
    pub height: f32,
    pub radius: f32,
    /// Where the idle stick ring is drawn, in pixels.
    pub stick_anchor: (f32, f32),
    /// Where the look pad's ring is drawn, in pixels.
    pub look_anchor: (f32, f32),
    /// The half-width that splits move from look.
    pub split: f32,
    /// The action buttons.
    pub buttons: Vec<ButtonGeometry>,
}

impl TouchLayout {
    pub fn new(width: f32, height: f32) -> Self {
        let width = width.max(1.0);
        let height = height.max(1.0);
        let radius = stick_radius(width, height);
        let big = radius * 0.55;
        let small = radius * 0.42;
        let buttons = vec![
            ButtonGeometry {
                kind: TouchButton::Jump,
                cx: width * 0.80,
                cy: height * 0.55,
                radius: big,
            },
            ButtonGeometry {
                kind: TouchButton::Sprint,
                cx: width * 0.90,
                cy: height * 0.72,
                radius: small,
            },
            ButtonGeometry {
                kind: TouchButton::Sneak,
                cx: width * 0.90,
                cy: height * 0.90,
                radius: small,
            },
            ButtonGeometry {
                kind: TouchButton::Fly,
                cx: width * 0.68,
                cy: height * 0.86,
                radius: small,
            },
            ButtonGeometry {
                kind: TouchButton::Break,
                cx: width * 0.62,
                cy: height * 0.70,
                radius: small,
            },
            ButtonGeometry {
                kind: TouchButton::Place,
                cx: width * 0.72,
                cy: height * 0.74,
                radius: small,
            },
            ButtonGeometry {
                kind: TouchButton::Craft,
                cx: width * 0.56,
                cy: height * 0.86,
                radius: small,
            },
        ];
        Self {
            width,
            height,
            radius,
            // Low and out of the way, but inside the safe area a display cutout
            // or gesture bar can take.
            stick_anchor: (width * 0.22, height * 0.74),
            look_anchor: (width * 0.82, height * 0.74),
            split: width / 2.0,
            buttons,
        }
    }

    /// The button under `pos`, if any.
    pub fn button_at(&self, pos: (f64, f64)) -> Option<TouchButton> {
        self.buttons.iter().find_map(|b| {
            let dx = pos.0 - f64::from(b.cx);
            let dy = pos.1 - f64::from(b.cy);
            if dx * dx + dy * dy <= f64::from(b.radius) * f64::from(b.radius) {
                Some(b.kind)
            } else {
                None
            }
        })
    }

    /// The hotbar slot rectangles `(x0, y0, x1, y1)`, in pixels.
    pub fn hotbar_slots(&self) -> Vec<(f32, f32, f32, f32)> {
        let slot = (self.width.min(self.height) * 0.09).clamp(40.0, 90.0);
        let gap = slot * 0.16;
        let count = 9.0;
        let total = count * slot + (count - 1.0) * gap;
        let x0 = (self.width - total) * 0.5;
        let y0 = self.height - slot - slot * 0.25;
        (0..9)
            .map(|i| {
                let x = x0 + i as f32 * (slot + gap);
                (x, y0, x + slot, y0 + slot)
            })
            .collect()
    }

    /// The hotbar slot under `pos`, if any.
    pub fn hotbar_at(&self, pos: (f64, f64)) -> Option<usize> {
        self.hotbar_slots().iter().position(|&(x0, y0, x1, y1)| {
            pos.0 >= f64::from(x0)
                && pos.0 <= f64::from(x1)
                && pos.1 >= f64::from(y0)
                && pos.1 <= f64::from(y1)
        })
    }

    /// Draws the controls for the current touch state into `out`.
    pub fn overlay(&self, touch: &TouchInput, out: &mut Overlay) {
        const IDLE_RING: [u8; 4] = [232, 240, 255, 60];
        const ACTIVE_RING: [u8; 4] = [255, 255, 255, 150];
        const TICKS: [u8; 4] = [232, 240, 255, 48];
        const KNOB: [u8; 4] = [255, 255, 255, 120];
        const LOOK_ACTIVE: [u8; 4] = [255, 235, 170, 130];

        let size = (self.width, self.height);
        let r = self.radius;
        let ring = (r * 0.06).max(2.0);

        // The look pad: a ring that brightens while a finger is on it.
        let look_ring = if touch.look.is_some() {
            LOOK_ACTIVE
        } else {
            IDLE_RING
        };
        out.ring(
            size,
            self.look_anchor.0,
            self.look_anchor.1,
            r * 0.55 - ring * 0.5,
            r * 0.55 + ring * 0.5,
            40,
            look_ring,
        );
        out.disc(
            size,
            self.look_anchor.0,
            self.look_anchor.1,
            r * 0.08,
            12,
            look_ring,
        );

        // The stick: idle it sits at its anchor; while held it follows the
        // finger, so the player can see where the centre actually is.
        let active = touch.stick.is_some();
        let (cx, cy) = if active {
            (touch.stick_origin.0 as f32, touch.stick_origin.1 as f32)
        } else {
            self.stick_anchor
        };
        let ring_color = if active { ACTIVE_RING } else { IDLE_RING };
        out.ring(size, cx, cy, r - ring * 0.5, r + ring * 0.5, 48, ring_color);
        if !active {
            out.cross_ticks(size, cx, cy, r * 0.35, r * 0.25, ring * 1.5, TICKS);
        }

        // The knob shows how far the stick is pushed.
        let kx = cx + (touch.stick_offset.0 as f32).clamp(-r, r);
        let ky = cy + (touch.stick_offset.1 as f32).clamp(-r, r);
        out.disc(size, kx, ky, r * 0.34, 24, KNOB);

        // The action buttons.
        for b in &self.buttons {
            let held = touch.button(b.kind);
            let (fill, glyph) = button_colors(b.kind, held);
            out.disc(size, b.cx, b.cy, b.radius, 24, fill);
            out.ring(
                size,
                b.cx,
                b.cy,
                b.radius - ring * 0.5,
                b.radius + ring * 0.5,
                28,
                if held { ACTIVE_RING } else { IDLE_RING },
            );
            glyph_shape(out, size, b, glyph);
        }
    }
}

fn button_colors(kind: TouchButton, held: bool) -> ([u8; 4], [u8; 4]) {
    let a = if held { 210 } else { 110 };
    match kind {
        TouchButton::Jump => ([70, 200, 120, a], [255, 255, 255, 220]),
        TouchButton::Sprint => ([80, 150, 255, a], [255, 255, 255, 220]),
        TouchButton::Sneak => ([240, 170, 70, a], [255, 255, 255, 220]),
        TouchButton::Fly => ([190, 130, 240, a], [255, 255, 255, 220]),
        TouchButton::Break => ([230, 90, 90, a], [255, 255, 255, 220]),
        TouchButton::Place => ([90, 210, 210, a], [255, 255, 255, 220]),
        TouchButton::Craft => ([210, 200, 120, a], [255, 255, 255, 220]),
    }
}

/// A thick line segment in pixels, used for the button glyphs.
fn px_line(
    out: &mut Overlay,
    size: (f32, f32),
    a: (f32, f32),
    b: (f32, f32),
    width: f32,
    color: [u8; 4],
) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = (dx * dx + dy * dy).sqrt().max(1e-6);
    let (nx, ny) = (-dy / len * width * 0.5, dx / len * width * 0.5);
    out.triangle(
        size,
        [
            [a.0 + nx, a.1 + ny],
            [b.0 + nx, b.1 + ny],
            [b.0 - nx, b.1 - ny],
        ],
        color,
    );
    out.triangle(
        size,
        [
            [a.0 + nx, a.1 + ny],
            [b.0 - nx, b.1 - ny],
            [a.0 - nx, a.1 - ny],
        ],
        color,
    );
}

/// A simple distinct glyph per button so they are tellable apart without text.
fn glyph_shape(out: &mut Overlay, size: (f32, f32), b: &ButtonGeometry, color: [u8; 4]) {
    let (x, y, s) = (b.cx, b.cy, b.radius * 0.45);
    match b.kind {
        TouchButton::Jump => {
            // Up triangle.
            out.triangle(
                size,
                [[x, y - s], [x - s, y + s * 0.8], [x + s, y + s * 0.8]],
                color,
            );
        }
        TouchButton::Sneak => {
            // Down triangle.
            out.triangle(
                size,
                [[x, y + s], [x - s, y - s * 0.8], [x + s, y - s * 0.8]],
                color,
            );
        }
        TouchButton::Sprint => {
            // Two right-pointing chevrons.
            for o in [0.0_f32, -s * 0.7] {
                out.triangle(
                    size,
                    [
                        [x + o - s * 0.4, y - s],
                        [x + o + s * 0.6, y],
                        [x + o - s * 0.4, y + s],
                    ],
                    color,
                );
            }
        }
        TouchButton::Fly => {
            // A small horizontal bar (a "wing").
            let (w, h) = (s * 1.1, s * 0.28);
            out.triangle(
                size,
                [[x - w, y - h], [x + w, y - h], [x + w, y + h]],
                color,
            );
            out.triangle(
                size,
                [[x - w, y - h], [x + w, y + h], [x - w, y + h]],
                color,
            );
        }
        TouchButton::Break => {
            // An X.
            let r = s * 0.95;
            px_line(out, size, (x - r, y - r), (x + r, y + r), s * 0.45, color);
            px_line(out, size, (x - r, y + r), (x + r, y - r), s * 0.45, color);
        }
        TouchButton::Place => {
            // A plus.
            let r = s * 0.95;
            px_line(out, size, (x - r, y), (x + r, y), s * 0.45, color);
            px_line(out, size, (x, y - r), (x, y + r), s * 0.45, color);
        }
        TouchButton::Craft => {
            // A 2×2 grid, matching the inventory's crafting square.
            let r = s * 0.55;
            let t = s * 0.30;
            for (dx, dy) in [(-r, -r), (r, -r), (-r, r), (r, r)] {
                out.rect(
                    size,
                    x + dx - t * 0.5,
                    y + dy - t * 0.5,
                    x + dx + t * 0.5,
                    y + dy + t * 0.5,
                    color,
                );
            }
        }
    }
}

/// Draws the nine-slot hotbar from the player inventory, highlighting the
/// selected slot and showing each stack's swatch, count and durability.
pub fn draw_hotbar(out: &mut Overlay, layout: &TouchLayout, inventory: &Inventory) {
    let size = (layout.width, layout.height);
    let selected = inventory.selected_slot() as usize;
    for (i, &(x0, y0, x1, y1)) in layout.hotbar_slots().iter().enumerate() {
        let sel = i == selected;
        let bg = if sel {
            [28, 28, 40, 210]
        } else {
            [18, 18, 26, 170]
        };
        out.rect(size, x0, y0, x1, y1, bg);
        let border = if sel {
            [255, 255, 255, 235]
        } else {
            [120, 120, 135, 140]
        };
        let t = 2.0;
        out.rect(size, x0, y0, x1, y0 + t, border);
        out.rect(size, x0, y1 - t, x1, y1, border);
        out.rect(size, x0, y0, x0 + t, y1, border);
        out.rect(size, x1 - t, y0, x1, y1, border);
        let Some(stack) = inventory.get(i) else {
            continue;
        };
        let inset = (x1 - x0) * 0.22;
        out.rect(
            size,
            x0 + inset,
            y0 + inset,
            x1 - inset,
            y1 - inset,
            item_color(stack),
        );
        if stack.count() > 1 {
            let h = ((y1 - y0) * 0.28).max(7.0);
            out.number(
                size,
                x0 + 2.0,
                y1 - h - 1.0,
                h,
                u32::from(stack.count()),
                [255, 255, 255, 245],
            );
        }
        if stack.max_damage() > 0 {
            let max = f32::from(stack.max_damage()).max(1.0);
            let left = 1.0 - (f32::from(stack.damage()) / max).clamp(0.0, 1.0);
            let y = y1 - 4.0;
            out.rect(size, x0 + 2.0, y, x1 - 2.0, y + 2.0, [40, 20, 20, 220]);
            if left > 0.0 {
                out.rect(
                    size,
                    x0 + 2.0,
                    y,
                    x0 + 2.0 + (x1 - x0 - 4.0) * left,
                    y + 2.0,
                    [80, 200, 90, 230],
                );
            }
        }
    }
}

/// The live state of the touch controls.
///
/// **Left half of the screen moves, right half looks.** The left half acts as a
/// floating stick: the point where the finger lands is the centre, and dragging
/// from it is the movement vector. The four action buttons sit on the right and
/// take priority over the look pad.
#[derive(Debug, Default)]
pub struct TouchInput {
    /// The finger driving movement.
    pub stick: Option<u64>,
    pub stick_origin: (f64, f64),
    pub stick_offset: (f64, f64),
    /// The finger driving the look.
    pub look: Option<u64>,
    pub look_last: (f64, f64),
    /// Which finger is holding each action button, by [`TouchButton::index`].
    held: [Option<u64>; 7],
}

impl TouchInput {
    /// A finger went down at `pos`. A press on a button takes it; otherwise the
    /// left half is the stick and the right half the look pad.
    pub fn down(&mut self, id: u64, pos: (f64, f64), layout: &TouchLayout) {
        if let Some(b) = layout.button_at(pos) {
            let i = b.index();
            if self.held[i].is_none() {
                self.held[i] = Some(id);
            }
            return;
        }
        if pos.0 < f64::from(layout.split) {
            // First finger on the left takes the stick; a second is ignored so
            // a stray thumb cannot fight it.
            if self.stick.is_none() {
                self.stick = Some(id);
                self.stick_origin = pos;
                self.stick_offset = (0.0, 0.0);
            }
        } else if self.look.is_none() {
            self.look = Some(id);
            self.look_last = pos;
        }
    }

    /// A finger moved. Returns the look delta in radians, if this finger is the
    /// look finger.
    pub fn moved(&mut self, id: u64, pos: (f64, f64), sensitivity: f32) -> Option<(f32, f32)> {
        if Some(id) == self.stick {
            self.stick_offset = (pos.0 - self.stick_origin.0, pos.1 - self.stick_origin.1);
            None
        } else if Some(id) == self.look {
            let dx = (pos.0 - self.look_last.0) as f32 * sensitivity;
            let dy = (pos.1 - self.look_last.1) as f32 * sensitivity;
            self.look_last = pos;
            Some((dx, dy))
        } else {
            None
        }
    }

    pub fn up(&mut self, id: u64) {
        if Some(id) == self.stick {
            self.stick = None;
            self.stick_offset = (0.0, 0.0);
        }
        if Some(id) == self.look {
            self.look = None;
        }
        for h in &mut self.held {
            if *h == Some(id) {
                *h = None;
            }
        }
    }

    pub fn cancel(&mut self) {
        *self = Self::default();
    }

    /// Whether `kind` is currently held.
    pub fn button(&self, kind: TouchButton) -> bool {
        self.held[kind.index()].is_some()
    }

    pub fn jump(&self) -> bool {
        self.button(TouchButton::Jump)
    }

    pub fn sneak(&self) -> bool {
        self.button(TouchButton::Sneak)
    }

    pub fn sprint(&self) -> bool {
        self.button(TouchButton::Sprint)
    }

    pub fn fly(&self) -> bool {
        self.button(TouchButton::Fly)
    }

    pub fn break_block(&self) -> bool {
        self.button(TouchButton::Break)
    }

    pub fn place_block(&self) -> bool {
        self.button(TouchButton::Place)
    }

    pub fn craft(&self) -> bool {
        self.button(TouchButton::Craft)
    }

    /// The stick as forward/strafe in `-1..=1`.
    pub fn movement(&self, layout: &TouchLayout) -> (f32, f32) {
        if self.stick.is_none() {
            return (0.0, 0.0);
        }
        let r = f64::from(layout.radius);
        // Screen y grows downward; forward is up.
        (
            (-self.stick_offset.1 / r).clamp(-1.0, 1.0) as f32,
            (self.stick_offset.0 / r).clamp(-1.0, 1.0) as f32,
        )
    }

    /// The stick as a fly camera input (kept for the fly toggle).
    pub fn input(&self, layout: &TouchLayout) -> crate::FlyInput {
        let (forward, strafe) = self.movement(layout);
        crate::FlyInput {
            forward,
            strafe,
            up: 0.0,
            boost: self.sprint(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> TouchLayout {
        TouchLayout::new(1000.0, 500.0)
    }

    #[test]
    fn the_left_half_drives_movement_and_the_right_half_the_look() {
        let l = layout();
        let mut t = TouchInput::default();
        t.down(1, (100.0, 400.0), &l);
        assert_eq!(t.moved(1, (110.0, 400.0), 0.006), None);
        assert_eq!(t.stick, Some(1));
        assert_eq!(t.look, None);

        t.down(2, (800.0, 400.0), &l);
        assert_eq!(t.look, Some(2));
        let (dx, _) = t.moved(2, (820.0, 400.0), 0.006).expect("a look delta");
        assert!(dx > 0.0);
    }

    #[test]
    fn dragging_up_moves_forward_and_right_moves_right() {
        let l = layout();
        let mut t = TouchInput::default();
        t.down(1, (200.0, 400.0), &l);
        t.moved(1, (200.0, 300.0), 0.006);
        let input = t.input(&l);
        assert!(input.forward > 0.0, "{input:?}");
        assert_eq!(input.strafe, 0.0);

        t.moved(1, (300.0, 400.0), 0.006);
        let input = t.input(&l);
        assert!(input.strafe > 0.0, "{input:?}");
        assert_eq!(input.forward, 0.0);
    }

    #[test]
    fn the_stick_is_clamped_to_one() {
        let l = layout();
        let mut t = TouchInput::default();
        t.down(1, (200.0, 400.0), &l);
        t.moved(1, (20_000.0, -20_000.0), 0.006);
        let input = t.input(&l);
        assert_eq!(input.strafe, 1.0);
        assert_eq!(input.forward, 1.0);
    }

    #[test]
    fn lifting_the_finger_stops_movement() {
        let l = layout();
        let mut t = TouchInput::default();
        t.down(1, (200.0, 400.0), &l);
        t.moved(1, (200.0, 300.0), 0.006);
        assert!(t.input(&l).forward > 0.0);
        t.up(1);
        assert_eq!(t.input(&l), crate::FlyInput::default());
    }

    #[test]
    fn cancelling_clears_every_finger() {
        let l = layout();
        let mut t = TouchInput::default();
        t.down(1, (100.0, 100.0), &l);
        t.down(2, (900.0, 100.0), &l);
        t.cancel();
        assert!(t.stick.is_none() && t.look.is_none());
        assert_eq!(t.input(&l), crate::FlyInput::default());
        assert!(!t.jump() && !t.sneak() && !t.sprint() && !t.fly());
    }

    #[test]
    fn a_third_finger_does_not_take_over() {
        let l = layout();
        let mut t = TouchInput::default();
        t.down(1, (100.0, 100.0), &l);
        t.down(2, (900.0, 100.0), &l);
        t.down(3, (150.0, 150.0), &l);
        t.down(4, (850.0, 150.0), &l);
        assert_eq!(t.stick, Some(1));
        assert_eq!(t.look, Some(2));
    }

    // --- the action buttons --------------------------------------------------

    #[test]
    fn each_button_is_hit_only_inside_its_circle() {
        let l = layout();
        for b in &l.buttons {
            let inside = (f64::from(b.cx), f64::from(b.cy));
            assert_eq!(l.button_at(inside), Some(b.kind));
            let outside = (f64::from(b.cx + b.radius + 4.0), f64::from(b.cy));
            assert_ne!(l.button_at(outside), Some(b.kind));
        }
    }

    #[test]
    fn pressing_a_button_sets_it_and_releasing_clears_it() {
        let l = layout();
        let jump = l
            .buttons
            .iter()
            .find(|b| b.kind == TouchButton::Jump)
            .copied()
            .unwrap();
        let mut t = TouchInput::default();
        t.down(7, (f64::from(jump.cx), f64::from(jump.cy)), &l);
        assert!(t.jump());
        assert_eq!(t.stick, None, "a button press is not the stick");
        t.up(7);
        assert!(!t.jump());
    }

    #[test]
    fn break_and_place_buttons_report_pressed() {
        let l = layout();
        let mut t = TouchInput::default();
        for b in &l.buttons {
            if b.kind == TouchButton::Break || b.kind == TouchButton::Place {
                t.down(
                    b.kind.index() as u64 + 20,
                    (f64::from(b.cx), f64::from(b.cy)),
                    &l,
                );
            }
        }
        assert!(t.break_block() && t.place_block());
        assert!(!t.jump());
    }

    #[test]
    fn the_hotbar_hit_tests_each_slot() {
        let l = layout();
        let slots = l.hotbar_slots();
        assert_eq!(slots.len(), 9);
        for (i, s) in slots.iter().enumerate() {
            let centre = (f64::from((s.0 + s.2) * 0.5), f64::from((s.1 + s.3) * 0.5));
            assert_eq!(l.hotbar_at(centre), Some(i));
        }
        assert_eq!(l.hotbar_at((1.0, 1.0)), None);
    }

    #[test]
    fn the_hotbar_draws_nine_slots() {
        let l = layout();
        let mut out = Overlay::new();
        let mut inventory = Inventory::new();
        inventory.set(
            0,
            Some(rscraft_items::ItemStack::new(
                rscraft_items::ItemId::STONE,
                12,
            )),
        );
        draw_hotbar(&mut out, &l, &inventory);
        assert!(out.triangles() >= 9 * 10, "{}", out.triangles());
    }

    #[test]
    fn all_action_buttons_can_be_held_at_once() {
        let l = layout();
        let mut t = TouchInput::default();
        for (i, b) in l.buttons.iter().enumerate() {
            t.down(i as u64 + 1, (f64::from(b.cx), f64::from(b.cy)), &l);
        }
        assert!(
            t.jump()
                && t.sneak()
                && t.sprint()
                && t.fly()
                && t.break_block()
                && t.place_block()
                && t.craft()
        );
    }

    // --- the visible controls ------------------------------------------------

    #[test]
    fn the_controls_are_drawn_even_with_no_finger() {
        let l = layout();
        let mut out = Overlay::new();
        l.overlay(&TouchInput::default(), &mut out);
        assert!(!out.is_empty(), "idle controls must be visible");
        // Both pads, the stick's ticks, its knob and the four buttons.
        assert!(out.triangles() > 40, "{}", out.triangles());
    }

    #[test]
    fn the_stick_follows_the_finger_and_moves_its_knob() {
        let l = layout();
        let mut idle = Overlay::new();
        l.overlay(&TouchInput::default(), &mut idle);

        let mut held = TouchInput::default();
        held.down(1, (400.0, 250.0), &l);
        held.moved(1, (460.0, 250.0), 0.006);
        let mut live = Overlay::new();
        l.overlay(&held, &mut live);

        assert_ne!(idle.vertices.len(), live.vertices.len());
        let anchor_ndc = 400.0 / 1000.0 * 2.0 - 1.0;
        assert!(
            live.vertices.iter().any(|v| v.pos[0] > anchor_ndc + 0.05),
            "the knob should follow the finger"
        );
    }

    #[test]
    fn the_knob_is_clamped_to_the_ring() {
        let l = layout();
        let mut t = TouchInput::default();
        t.down(1, (400.0, 250.0), &l);
        t.moved(1, (9_000.0, -9_000.0), 0.006);
        let mut out = Overlay::new();
        l.overlay(&t, &mut out);
        for v in &out.vertices {
            assert!((-1.001..=1.001).contains(&v.pos[0]), "{v:?}");
            assert!((-1.001..=1.001).contains(&v.pos[1]), "{v:?}");
        }
    }

    #[test]
    fn the_radius_is_bounded_on_any_screen() {
        assert_eq!(stick_radius(300.0, 300.0), 56.0);
        assert_eq!(stick_radius(4000.0, 2000.0), 200.0);
    }
}
