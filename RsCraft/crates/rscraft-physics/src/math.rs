//! Trigonometry the way 1.8 computes it, plus the numeric constants this crate
//! depends on.
//!
//! 1.8 does not call `Math.sin` in the movement path. `MathHelper.sin`/`cos`
//! index a 65 536-entry table built once from `sin(i * 2π / 65536)`, and the
//! index is `(int)(angle * 10430.378) & 0xFFFF`. Squaring off angles into that
//! table (rather than using a continuous `sin`) is what makes diagonal movement
//! land on vanilla's exact tick positions, so it is reproduced here.

use std::f64::consts::PI;
use std::sync::LazyLock;

/// `MathHelper.SIN_TABLE`: 65 536 `f32` samples of one full turn.
static SIN_TABLE: LazyLock<Vec<f32>> = LazyLock::new(|| {
    (0..65536)
        .map(|i| (f64::from(i) * PI * 2.0 / 65536.0).sin() as f32)
        .collect()
});

/// `MathHelper.sin`: table lookup at `(int)(value * 10430.378F) & 0xFFFF`.
#[inline]
pub fn sin(value: f32) -> f32 {
    let index = ((value * 10430.378_f32) as i32 & 0xFFFF) as usize;
    SIN_TABLE[index]
}

/// `MathHelper.cos`: identical to [`sin`] but offset by a quarter turn
/// (`+ 16384`), which is how vanilla avoids a second table.
#[inline]
pub fn cos(value: f32) -> f32 {
    let index = ((value * 10430.378_f32 + 16384.0_f32) as i32 & 0xFFFF) as usize;
    SIN_TABLE[index]
}

/// `(float)Math.PI / 180.0F`, the degrees-to-radians factor used inline in the
/// movement code (`yaw * (float)Math.PI / 180.0F`, evaluated left to right).
pub const DEG_TO_RAD_F32: f32 = PI as f32 / 180.0;

// ---------------------------------------------------------------------------
// Movement constants. Names in comments are the 1.8 field/method they mirror.
// ---------------------------------------------------------------------------

/// Base `MOVEMENT_SPEED` attribute for a player (`landMovementFactor`).
pub const WALK_SPEED: f32 = 0.1;
/// Sprinting multiplies the speed attribute by `1 + 0.3` (`MULTIPLY_TOTAL`).
pub const SPRINT_SPEED_FACTOR: f64 = 1.3;
/// `getJumpUpwardsMotion()` — `0.42F`.
pub const JUMP_UPWARDS_MOTION_F32: f32 = 0.42;
/// Sprinting adds `0.2` of horizontal acceleration toward facing on jump.
pub const SPRINT_JUMP_BOOST_F32: f32 = 0.2;
/// Air control per tick when not grounded (`jumpMovementFactor`), `0.02F`.
pub const JUMP_MOVEMENT_FACTOR: f32 = 0.02;
/// Sneaking scales the raw movement input by `0.3` (`EntityPlayerSP`), giving
/// the well-known `1.295` blocks/s crouch-walk.
pub const SNEAK_INPUT_MULT: f32 = 0.3;

/// Gravity removed from `motionY` each tick, `0.08D`.
pub const GRAVITY: f64 = 0.08;
/// Vertical drag each tick, `0.9800000190734863D` (the double nearest `0.98F`).
pub const VERTICAL_DRAG: f64 = 0.980_000_019_073_486_3;
/// Air/horizontal base drag, `0.91F`.
pub const AIR_DRAG_F32: f32 = 0.91;
/// `Block.slipperiness` for ordinary blocks; ground drag is `0.6 * 0.91`.
pub const DEFAULT_SLIPPERINESS: f32 = 0.6;
/// The `0.16277136` in `0.16277136 / (f * f * f)`; with default slipperiness it
/// makes the acceleration divisor exactly `1`.
pub const ACCEL_DIVISOR: f32 = 0.16277136;

/// `|motion|` below this is clamped to zero. `0.005D` in 1.8 (it became 0.003
/// in 1.9, which is why 1.8's jump peaks at 1.249 rather than 1.252).
pub const MOTION_THRESHOLD: f64 = 0.005;
/// `jumpTicks` reset after a jump: holding jump re-triggers every 10 ticks.
pub const JUMP_COOLDOWN_TICKS: i32 = 10;

/// Player bounding box width and height, `0.6F` × `1.8F`.
pub const PLAYER_WIDTH: f32 = 0.6;
pub const PLAYER_HEIGHT: f32 = 1.8;
/// `stepHeight` — the tallest lip the player climbs without jumping, `0.6F`.
pub const STEP_HEIGHT: f32 = 0.6;
/// The `0.05` nudge used by the sneaking edge clamp.
pub const EDGE_STEP: f64 = 0.05;

/// Ticks per second. Movement is defined per tick; the block-per-second figures
/// quoted by the tests are `per_tick * 20`.
pub const TICKS_PER_SECOND: f64 = 20.0;
