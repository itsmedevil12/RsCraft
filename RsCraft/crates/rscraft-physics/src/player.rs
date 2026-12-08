//! The player and one tick of 1.8.9 movement.
//!
//! The flow mirrors vanilla's `EntityLivingBase.onLivingUpdate` around the part
//! that moves a player on land:
//!
//! 1. `jumpTicks` countdown, then the `|motion| < 0.005` clamp.
//! 2. Jump handling: on the ground with the cooldown expired, `jump()`.
//! 3. Scale the input by `0.98` and a single call to
//!    [`Player::move_entity_with_heading`], which does the acceleration, the
//!    axis-separated `move_entity` collision, and then gravity and drag.
//!
//! Only the on-land branch is implemented. Water, lava, ladders and creative
//! flight are deliberately out of scope; see the README.

use crate::Vec3;
use crate::aabb::Aabb;
use crate::java::floor_i32;
use crate::math::{
    self, ACCEL_DIVISOR, AIR_DRAG_F32, EDGE_STEP, GRAVITY, JUMP_COOLDOWN_TICKS,
    JUMP_MOVEMENT_FACTOR, JUMP_UPWARDS_MOTION_F32, MOTION_THRESHOLD, PLAYER_HEIGHT, PLAYER_WIDTH,
    SNEAK_INPUT_MULT, SPRINT_JUMP_BOOST_F32, SPRINT_SPEED_FACTOR, STEP_HEIGHT, VERTICAL_DRAG,
    WALK_SPEED,
};
use crate::world::World;
use std::f32::consts::PI;

/// Per-tick input, already resolved from key state (`0`/`±1` for motion axes).
#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    /// `moveForward`: `+1` forward, `-1` back, `0` none.
    pub forward: f32,
    /// `moveStrafing`: `+1` left, `-1` right.
    pub strafe: f32,
    /// Jump key held.
    pub jump: bool,
    /// Crouch key held.
    pub sneak: bool,
    /// Sprinting active this tick.
    pub sprint: bool,
}

/// A player: double-precision position and velocity, `f32` facing and input.
#[derive(Clone, Debug)]
pub struct Player {
    /// Feet position (`getEntityBoundingBox().minY`); the box is `width`×`height`
    /// centred on `pos.x`/`pos.z` and rising from `pos.y`.
    pub pos: Vec3,
    pub prev_pos: Vec3,
    /// `motionX/Y/Z`, `f64` like vanilla.
    pub motion: Vec3,
    /// `rotationYaw` in degrees.
    pub yaw: f32,

    pub on_ground: bool,
    pub is_collided_horizontally: bool,
    pub is_collided_vertically: bool,
    pub sprinting: bool,
    pub sneaking: bool,
    is_jumping: bool,
    jump_ticks: i32,

    move_strafing: f32,
    move_forward: f32,

    /// `stepHeight`.
    pub step_height: f32,
    pub width: f32,
    pub height: f32,
}

impl Player {
    /// A player standing at `(x, y, z)` (feet height `y`), no motion, yaw 0.
    pub fn new(x: f64, y: f64, z: f64) -> Self {
        let pos = Vec3::new(x, y, z);
        Self {
            pos,
            prev_pos: pos,
            motion: Vec3::default(),
            yaw: 0.0,
            on_ground: false,
            is_collided_horizontally: false,
            is_collided_vertically: false,
            sprinting: false,
            sneaking: false,
            is_jumping: false,
            jump_ticks: 0,
            move_strafing: 0.0,
            move_forward: 0.0,
            step_height: STEP_HEIGHT,
            width: PLAYER_WIDTH,
            height: PLAYER_HEIGHT,
        }
    }

    /// `getEntityBoundingBox()`.
    pub fn bounding_box(&self) -> Aabb {
        let half = f64::from(self.width) / 2.0;
        Aabb::new(
            self.pos.x - half,
            self.pos.y,
            self.pos.z - half,
            self.pos.x + half,
            self.pos.y + f64::from(self.height),
            self.pos.z + half,
        )
    }

    /// `getAIMoveSpeed()` — the base land speed, boosted while sprinting.
    ///
    /// The player's `MOVEMENT_SPEED` attribute is `0.1`; sprinting multiplies it
    /// by `1.3`, so `0.13`. Kept in `f32` because `landMovementFactor` is a
    /// `float` and `moveFlying` consumes an `f32` friction term.
    pub fn ai_move_speed(&self) -> f32 {
        if self.sprinting {
            (f64::from(WALK_SPEED) * SPRINT_SPEED_FACTOR) as f32
        } else {
            WALK_SPEED
        }
    }

    /// Advances the player one tick (20 TPS).
    pub fn tick<W: World>(&mut self, world: &W, input: Input) {
        self.prev_pos = self.pos;

        // `if (jumpTicks > 0) --jumpTicks;`
        if self.jump_ticks > 0 {
            self.jump_ticks -= 1;
        }

        // `if (Math.abs(motion) < 0.005) motion = 0;` on each axis.
        for m in [&mut self.motion.x, &mut self.motion.y, &mut self.motion.z] {
            if m.abs() < MOTION_THRESHOLD {
                *m = 0.0;
            }
        }

        // Jump handling.
        self.is_jumping = input.jump;
        self.sneaking = input.sneak;
        self.sprinting = input.sprint;
        if self.is_jumping {
            if self.on_ground && self.jump_ticks == 0 {
                self.jump();
                self.jump_ticks = JUMP_COOLDOWN_TICKS;
            }
        } else {
            self.jump_ticks = 0;
        }

        // Travel: sneak slow-down, then the `0.98` input scale, then move.
        let (mut raw_forward, mut raw_strafe) = (input.forward, input.strafe);
        if self.sneaking {
            raw_forward *= SNEAK_INPUT_MULT;
            raw_strafe *= SNEAK_INPUT_MULT;
        }
        self.move_forward = raw_forward * 0.98;
        self.move_strafing = raw_strafe * 0.98;
        let (forward, strafe) = (self.move_forward, self.move_strafing);
        self.move_entity_with_heading(world, strafe, forward);
    }

    /// `jump()`: set vertical speed, and add the sprint boost toward facing.
    fn jump(&mut self) {
        self.motion.y = f64::from(JUMP_UPWARDS_MOTION_F32);
        if self.sprinting {
            // `float f = this.rotationYaw * 0.017453292F;`
            let f = self.yaw * 0.017_453_292_f32;
            self.motion.x -= f64::from(math::sin(f) * SPRINT_JUMP_BOOST_F32);
            self.motion.z += f64::from(math::cos(f) * SPRINT_JUMP_BOOST_F32);
        }
    }

    /// `moveFlying`: turn strafe/forward into an acceleration along `yaw`.
    ///
    /// All intermediate arithmetic is `f32`, and the result is widened to `f64`
    /// only for the final add into `motion`, exactly as vanilla mixes `float`
    /// and `double` here. The `if f < 1.0 { f = 1.0 }` clamp is why holding only
    /// "forward" gives `0.98 * friction` rather than `friction`.
    fn move_flying(&mut self, strafe: f32, forward: f32, friction: f32) {
        let mut f = strafe * strafe + forward * forward;
        if f >= 1.0e-4_f32 {
            f = f.sqrt();
            if f < 1.0 {
                f = 1.0;
            }
            f = friction / f;
            let strafe = strafe * f;
            let forward = forward * f;
            // `this.rotationYaw * (float)Math.PI / 180.0F`, left to right.
            let angle = self.yaw * PI / 180.0;
            let f1 = math::sin(angle);
            let f2 = math::cos(angle);
            self.motion.x += f64::from(strafe * f2 - forward * f1);
            self.motion.z += f64::from(forward * f2 + strafe * f1);
        }
    }

    /// `moveEntityWithHeading`, on-land branch.
    ///
    /// Order matters and matches 1.8: accelerate, move (using the *current*
    /// vertical speed, so the jump tick really rises `0.42`), then apply gravity
    /// `(motionY - 0.08) * 0.98` and the `f3` horizontal drag. Doing gravity
    /// before the move would peak the jump at ~0.85 instead of ~1.25.
    fn move_entity_with_heading<W: World>(&mut self, world: &W, strafe: f32, forward: f32) {
        let mut f3 = ground_drag(world, self);
        let f4 = ACCEL_DIVISOR / (f3 * f3 * f3);
        let f5 = if self.on_ground {
            self.ai_move_speed() * f4
        } else {
            JUMP_MOVEMENT_FACTOR
        };
        self.move_flying(strafe, forward, f5);

        // Recompute f3 (on_ground has not changed since the first computation).
        f3 = ground_drag(world, self);

        let (mx, my, mz) = (self.motion.x, self.motion.y, self.motion.z);
        self.move_entity(world, mx, my, mz);

        self.motion.y -= GRAVITY;
        self.motion.y *= VERTICAL_DRAG;
        self.motion.x *= f64::from(f3);
        self.motion.z *= f64::from(f3);
    }

    /// `Entity.moveEntity`: sneaking edge clamp, then Y–X–Z axis resolution,
    /// then the optional step-up, then position/collision-flag bookkeeping.
    fn move_entity<W: World>(&mut self, world: &W, x: f64, y: f64, z: f64) {
        let (mut x, mut y, mut z) = (x, y, z);

        // Sneaking edge clamp. Only while grounded; nudges x/z back toward zero
        // in 0.05 steps until the box swept one block down is over solid ground.
        if self.on_ground && self.sneaking {
            let bb = self.bounding_box();
            while x != 0.0 && !world.cell_range_occupied(&bb.offset(x, -1.0, 0.0)) {
                if x.abs() <= EDGE_STEP {
                    x = 0.0;
                } else if x > 0.0 {
                    x -= EDGE_STEP;
                } else {
                    x += EDGE_STEP;
                }
            }
            while z != 0.0 && !world.cell_range_occupied(&bb.offset(0.0, -1.0, z)) {
                if z.abs() <= EDGE_STEP {
                    z = 0.0;
                } else if z > 0.0 {
                    z -= EDGE_STEP;
                } else {
                    z += EDGE_STEP;
                }
            }
            while x != 0.0 && z != 0.0 && !world.cell_range_occupied(&bb.offset(x, -1.0, z)) {
                if x.abs() <= EDGE_STEP {
                    x = 0.0;
                } else if x > 0.0 {
                    x -= EDGE_STEP;
                } else {
                    x += EDGE_STEP;
                }
                if z.abs() <= EDGE_STEP {
                    z = 0.0;
                } else if z > 0.0 {
                    z -= EDGE_STEP;
                } else {
                    z += EDGE_STEP;
                }
            }
        }

        // Requested displacement the collision resolver works from. Captured
        // after the sneak clamp, so a clamp that merely stops the player at a
        // ledge is not mistaken for a wall collision (which would trigger a
        // step).
        let (d3, d4, d5) = (x, y, z);

        // Axis-separated resolution against every block the sweep touches.
        let mut bb = self.bounding_box();
        let colliders = world.get_colliders(&bb.add_coord(x, y, z));

        if y != 0.0 {
            for c in &colliders {
                y = c.calculate_y_offset(&bb, y);
            }
            bb = bb.offset(0.0, y, 0.0);
        }
        if x != 0.0 {
            for c in &colliders {
                x = c.calculate_x_offset(&bb, x);
            }
            if x != 0.0 {
                bb = bb.offset(x, 0.0, 0.0);
            }
        }
        if z != 0.0 {
            for c in &colliders {
                z = c.calculate_z_offset(&bb, z);
            }
            if z != 0.0 {
                bb = bb.offset(0.0, 0.0, z);
            }
        }

        // Step-up: `Entity.moveEntity` attempts it when `stepHeight > 0` and the
        // entity was grounded or just landed — `flag1 = onGround || (d4 != y &&
        // d4 < 0)` — and horizontal motion was blocked. That deliberately
        // includes the tick a jump starts (onGround is still set from the
        // previous tick), which is vanilla's jump-cancel. There is no `dy <= 0`
        // gate; only the extra `fallDistance < 0.05` gate is not modelled here
        // (fall distance is treated as 0, which holds while grounded).
        let horizontal_blocked = d3 != x || d5 != z;
        let may_step = self.on_ground || (d4 != y && d4 < 0.0);
        if self.step_height > 0.0 && may_step && horizontal_blocked {
            if let Some((sx, sy, sz, stepped_bb)) = self.try_step(world, d3, d5) {
                if sx * sx + sz * sz > x * x + z * z {
                    x = sx;
                    y = sy;
                    z = sz;
                    bb = stepped_bb;
                }
            }
        }

        // Commit position (players have `yOffset` 0, so `pos.y` is `minY`).
        self.pos.x = (bb.min_x + bb.max_x) / 2.0;
        self.pos.y = bb.min_y;
        self.pos.z = (bb.min_z + bb.max_z) / 2.0;

        self.is_collided_horizontally = d3 != x || d5 != z;
        self.is_collided_vertically = d4 != y;
        self.on_ground = self.is_collided_vertically && d4 < 0.0;

        // A blocked axis cancels that axis's momentum. For Y this is what makes
        // a landed player's motionY settle at -0.08 * 0.98 each tick instead of
        // accumulating, and what stops a jump dead at a ceiling.
        if d3 != x {
            self.motion.x = 0.0;
        }
        if d4 != y {
            self.motion.y = 0.0;
        }
        if d5 != z {
            self.motion.z = 0.0;
        }
    }

    /// Attempts a step onto a ledge, returning the crossed horizontal
    /// displacement, the net vertical displacement, and the resulting box.
    ///
    /// Mirrors 1.8's step assist: raise the box by up to `stepHeight` (clipped by
    /// any ceiling with `calculateYOffset`, so a partial block the box clears
    /// does not stop it), cross X then Z at the raised height, then drop back
    /// down with `calculateYOffset`. A cell-range headroom test would wrongly
    /// block stepping past a slab whose *cell* overlaps even when its *box* does
    /// not, which is why the raise is resolved by real offsets here.
    fn try_step<W: World>(
        &self,
        world: &W,
        step_x: f64,
        step_z: f64,
    ) -> Option<(f64, f64, f64, Aabb)> {
        let step = f64::from(self.step_height);
        let orig = self.bounding_box();

        // Raise by up to `step`, clipped by anything overhead.
        let mut up = step;
        for c in world.get_colliders(&orig.add_coord(step_x, up, step_z)) {
            up = c.calculate_y_offset(&orig, up);
        }
        if up <= 0.0 {
            return None;
        }
        let raised = orig.offset(0.0, up, 0.0);

        // Cross at the raised height, resolving X then Z against the same sweep.
        let colliders = world.get_colliders(&raised.add_coord(step_x, 0.0, step_z));
        let mut sx = step_x;
        for c in &colliders {
            sx = c.calculate_x_offset(&raised, sx);
        }
        let after_x = raised.offset(sx, 0.0, 0.0);
        let mut sz = step_z;
        for c in &colliders {
            sz = c.calculate_z_offset(&after_x, sz);
        }
        let after_z = after_x.offset(0.0, 0.0, sz);

        // Drop back down onto whatever is under the new position.
        let mut sy = -up;
        for c in world.get_colliders(&after_z.add_coord(0.0, sy, 0.0)) {
            sy = c.calculate_y_offset(&after_z, sy);
        }
        let landed = after_z.offset(0.0, sy, 0.0);

        Some((sx, sy, sz, landed))
    }
}

/// `f3` before the drag multiply: `slipperiness * 0.91` when grounded, `0.91`
/// in air. The slipperiness comes from the block one below the feet.
fn ground_drag<W: World>(world: &W, p: &Player) -> f32 {
    if p.on_ground {
        let bx = floor_i32(p.pos.x);
        let by = floor_i32(p.bounding_box().min_y) - 1;
        let bz = floor_i32(p.pos.z);
        world.slipperiness(bx, by, bz) * AIR_DRAG_F32
    } else {
        AIR_DRAG_F32
    }
}
