//! Minecraft Java 1.8.9 player movement, as a standalone crate.
//!
//! A 20 TPS tick of walking, sprinting, sneaking, jumping, gravity, air/ground
//! drag, block friction, axis-separated AABB collision and a 0.6 step-up, all
//! against a tiny [`World`] trait. There is no renderer, no networking and no
//! block registry: the world only answers "collision box?" and "slipperiness?".
//!
//! # Precision
//!
//! 1.8 mixes `double` (positions, velocity) and `float` (facing, input, friction
//! terms) in a specific order, and the order changes the numbers. This crate
//! keeps the same split and the same operation order:
//!
//! * position and `motionX/Y/Z` are `f64`;
//! * `moveFlying`, the friction factor `f3`, the acceleration divisor `f4` and
//!   the speed factor `f5` are `f32`; a `float` result that vanilla widens into
//!   `motion` is widened here too (`f64::from(x)`);
//! * `MathHelper.sin`/`cos` are the 65 536-entry table vanilla uses, not a
//!   continuous `sin`.
//!
//! Gravity (`(motionY - 0.08) * 0.98`) is applied *after* the move, so the jump
//! tick really rises `0.42`; and a `|motion| < 0.005` clamp zeroes the last tiny
//! jump step, which is why the peak is `1.249` rather than 1.9's `1.252`.
//!
//! # Example
//!
//! ```
//! use rscraft_physics::{Input, Player, World, aabb::Aabb};
//!
//! /// A single layer of full blocks with their tops at `y = top`.
//! struct Flat { top: i32 }
//! impl World for Flat {
//!     fn collision_box(&self, x: i32, y: i32, z: i32) -> Option<Aabb> {
//!         (y < self.top).then(|| Aabb::block(x, y, z))
//!     }
//! }
//!
//! let world = Flat { top: 64 };
//! let mut player = Player::new(0.5, 64.0, 0.5);
//! let input = Input { forward: 1.0, ..Input::default() };
//! for _ in 0..40 {
//!     player.tick(&world, input);
//! }
//! assert!(player.on_ground);
//! assert!(player.pos.z > 0.5); // walked toward +Z at yaw 0
//! ```

#![forbid(unsafe_code)]

pub mod aabb;
pub mod java;
pub mod math;
pub mod player;
pub mod world;

pub use aabb::Aabb;
pub use math::{TICKS_PER_SECOND, cos, sin};
pub use player::{Input, Player};
pub use world::World;

/// A `f64` 3-vector for positions and velocities, like vanilla's per-axis
/// `posX/posY/posZ` and `motionX/motionY/motionZ` kept together.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3 {
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    /// Straight-line length (`sqrt(x² + y² + z²)`).
    pub fn length(self) -> f64 {
        (self.x * self.x + self.y * self.y + self.z * self.z).sqrt()
    }
}
