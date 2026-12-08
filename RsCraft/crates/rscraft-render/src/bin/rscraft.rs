//! RsCraft: a flat 1.8-style world you can walk around and edit.
//!
//! Walk: WASD, Space jump, Shift sprint, Ctrl sneak, mouse look.
//! Edit: left-click breaks, right-click places; 1-5 or the wheel pick a hotbar
//! slot (stone, dirt, grass, slab, stairs). Fly (debug): press F.
//! Escape quits.

fn main() -> Result<(), Box<dyn std::error::Error>> {
    rscraft_render::app::run()
}
