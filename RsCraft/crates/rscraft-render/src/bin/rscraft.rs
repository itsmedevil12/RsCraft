//! RsCraft: a flat 1.8-style world you can walk around.
//!
//! Walk: WASD, Space to jump, Shift to sprint, Ctrl to sneak, mouse to look.
//! Fly (debug): press F; then Space/Ctrl are up/down and Shift boosts.
//! Escape quits.

fn main() -> Result<(), Box<dyn std::error::Error>> {
    rscraft_render::app::run()
}
