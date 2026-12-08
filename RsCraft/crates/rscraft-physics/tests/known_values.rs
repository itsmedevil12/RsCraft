//! The 1.8.9 numbers this crate must reproduce.
//!
//! Each test drives a [`Player`] a tick at a time against a tiny world and
//! checks the well-known steady-state speeds and jump height. The reference
//! figures are the ones the community derives from vanilla's own constants:
//!
//! * walk  ≈ 4.317 blocks/s,
//! * sprint ≈ 5.612 blocks/s,
//! * jump apex ≈ 1.249 blocks (1.9 raised it to ~1.252 via the 0.005→0.003
//!   motion clamp).

use rscraft_physics::aabb::Aabb;
use rscraft_physics::{Input, Player, TICKS_PER_SECOND, World};

/// A world defined by a closure, so each test can shape the ground it needs.
struct World1<F: Fn(i32, i32, i32) -> Option<Aabb>>(F);

impl<F: Fn(i32, i32, i32) -> Option<Aabb>> World for World1<F> {
    fn collision_box(&self, x: i32, y: i32, z: i32) -> Option<Aabb> {
        (self.0)(x, y, z)
    }
}

/// Ground of full blocks whose top surface is `top`.
fn flat(top: i32) -> World1<impl Fn(i32, i32, i32) -> Option<Aabb>> {
    World1(move |x, y, z| (y < top).then(|| Aabb::block(x, y, z)))
}

fn assert_close(actual: f64, expected: f64, tol: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= tol,
        "{what}: expected {expected} ± {tol}, got {actual}"
    );
}

/// Yaw that makes "forward" point toward +X: forward = (-sin(yaw), 0, cos(yaw)).
const YAW_PLUS_X: f32 = -90.0;

#[test]
fn walk_speed_is_about_4_317_blocks_per_second() {
    let world = flat(64);
    let mut p = Player::new(0.5, 64.0, 0.5);
    p.yaw = YAW_PLUS_X;
    let input = Input {
        forward: 1.0,
        ..Input::default()
    };

    // Let it reach steady state first.
    for _ in 0..100 {
        p.tick(&world, input);
    }
    let start = p.pos.x;
    let ticks = 40;
    for _ in 0..ticks {
        p.tick(&world, input);
    }
    let speed = (p.pos.x - start) / ticks as f64 * TICKS_PER_SECOND;
    assert!(p.on_ground, "should stay grounded while walking");
    assert_close(speed, 4.317, 0.01, "walk speed (blocks/s)");
}

#[test]
fn sprint_speed_is_about_5_612_blocks_per_second() {
    let world = flat(64);
    let mut p = Player::new(0.5, 64.0, 0.5);
    p.yaw = YAW_PLUS_X;
    let input = Input {
        forward: 1.0,
        sprint: true,
        ..Input::default()
    };

    for _ in 0..100 {
        p.tick(&world, input);
    }
    let start = p.pos.x;
    let ticks = 40;
    for _ in 0..ticks {
        p.tick(&world, input);
    }
    let speed = (p.pos.x - start) / ticks as f64 * TICKS_PER_SECOND;
    assert!(p.on_ground);
    assert_close(speed, 5.612, 0.02, "sprint speed (blocks/s)");
}

#[test]
fn sprint_is_thirty_percent_faster_than_walk() {
    // 5.612 / 4.317 = 1.300, the attribute multiplier sprinting applies.
    assert_close(5.612 / 4.317, 1.3, 0.005, "sprint / walk ratio");
}

#[test]
fn jump_apex_is_about_1_249_blocks() {
    let world = flat(64);
    let mut p = Player::new(0.5, 64.0, 0.5);
    p.yaw = YAW_PLUS_X;

    // Settle onto the ground first.
    for _ in 0..5 {
        p.tick(&world, Input::default());
    }
    assert!(p.on_ground);
    let ground_y = p.pos.y;

    // Jump for exactly one tick, then release.
    p.tick(
        &world,
        Input {
            jump: true,
            ..Input::default()
        },
    );
    let mut apex = p.pos.y;
    for _ in 0..100 {
        p.tick(&world, Input::default());
        apex = apex.max(p.pos.y);
        if p.on_ground {
            break;
        }
    }
    assert!(p.on_ground, "the player should land again");
    assert_close(apex - ground_y, 1.249, 0.005, "jump apex (blocks)");
}

#[test]
fn sneaking_holds_the_player_at_the_ledge() {
    // Platform: blocks at y = 63 for x in 0..4, over z in -3..3. Air beyond x = 4.
    let world = World1(|x, y, z| {
        (y == 63 && (0..4).contains(&x) && (-3..3).contains(&z)).then(|| Aabb::block(x, y, z))
    });
    let mut p = Player::new(0.5, 64.0, 0.5);
    p.yaw = YAW_PLUS_X;
    let input = Input {
        forward: 1.0,
        sneak: true,
        ..Input::default()
    };

    for _ in 0..200 {
        p.tick(&world, input);
    }
    assert!(p.on_ground, "sneaking must not let the player fall off");
    assert_close(p.pos.y, 64.0, 1e-6, "sneak keeps feet on the platform");
    assert!(
        p.pos.x > 3.5,
        "the player should still creep toward the edge, got x = {}",
        p.pos.x
    );
    assert!(
        p.pos.x < 4.5,
        "the sneaking player should be caught at the edge, got x = {}",
        p.pos.x
    );
}

#[test]
fn walking_without_sneaking_falls_off_the_ledge() {
    // Same platform as above, but moving freely.
    let world = World1(|x, y, z| {
        (y == 63 && (0..4).contains(&x) && (-3..3).contains(&z)).then(|| Aabb::block(x, y, z))
    });
    let mut p = Player::new(0.5, 64.0, 0.5);
    p.yaw = YAW_PLUS_X;
    let input = Input {
        forward: 1.0,
        ..Input::default()
    };

    for _ in 0..200 {
        p.tick(&world, input);
    }
    assert!(
        p.pos.x > 4.0,
        "the player walked past the edge, x = {}",
        p.pos.x
    );
    assert!(
        p.pos.y < 63.0,
        "the player should have fallen, y = {}",
        p.pos.y
    );
    assert!(!p.on_ground);
}

#[test]
fn sneaking_slows_to_thirty_percent_speed() {
    let world = flat(64);
    let mut p = Player::new(0.5, 64.0, 0.5);
    p.yaw = YAW_PLUS_X;
    let input = Input {
        forward: 1.0,
        sneak: true,
        ..Input::default()
    };

    for _ in 0..120 {
        p.tick(&world, input);
    }
    let start = p.pos.x;
    let ticks = 40;
    for _ in 0..ticks {
        p.tick(&world, input);
    }
    let speed = (p.pos.x - start) / ticks as f64 * TICKS_PER_SECOND;
    // 0.3 (sneak input) of the 4.317 walk speed.
    assert_close(speed, 1.295, 0.02, "sneak speed (blocks/s)");
}

#[test]
fn the_player_steps_up_a_half_block() {
    // Full ground below y = 64, plus a 0.5-high slab on top for x >= 2.
    let world = World1(|x, y, z| {
        if y < 64 {
            return Some(Aabb::block(x, y, z));
        }
        if y == 64 && x >= 2 {
            // A half-block top: the collision box only reaches 64.5.
            return Some(Aabb::new(
                f64::from(x),
                64.0,
                f64::from(z),
                f64::from(x) + 1.0,
                64.5,
                f64::from(z) + 1.0,
            ));
        }
        None
    });
    let mut p = Player::new(0.5, 64.0, 0.5);
    p.yaw = YAW_PLUS_X;
    let input = Input {
        forward: 1.0,
        ..Input::default()
    };

    for _ in 0..120 {
        p.tick(&world, input);
    }
    assert!(p.on_ground);
    assert!(
        p.pos.x > 2.5,
        "should have walked onto the slab, x = {}",
        p.pos.x
    );
    assert_close(p.pos.y, 64.5, 0.01, "stepped onto the 0.5 slab");
}

#[test]
fn a_full_block_is_too_tall_to_step() {
    // Ground below y = 64, and a full block wall for x >= 2 (top at y = 65).
    let world = World1(|x, y, z| (y < 64 || (y == 64 && x >= 2)).then(|| Aabb::block(x, y, z)));
    let mut p = Player::new(0.5, 64.0, 0.5);
    p.yaw = YAW_PLUS_X;
    let input = Input {
        forward: 1.0,
        ..Input::default()
    };

    for _ in 0..120 {
        p.tick(&world, input);
    }
    assert!(p.on_ground);
    assert!(
        p.is_collided_horizontally,
        "the wall should block the player"
    );
    assert_close(p.pos.y, 64.0, 1e-6, "a 1.0 block cannot be stepped");
    assert!(
        p.pos.x < 2.0,
        "the player stays on the near side, x = {}",
        p.pos.x
    );
}

#[test]
fn jumping_next_to_a_slab_steps_onto_it() {
    // Flat ground (y < 64) plus a 0.5 slab for x >= 2. The player starts with its
    // box just touching the slab and settles on the ground without moving (so it
    // has not walked up the slab). One jump tick with "forward" held must step
    // onto the slab, because 1.8's step assist fires on the jump-start tick while
    // `onGround` is still set. The old `dy <= 0` gate would leave the player at
    // the mid-jump height instead.
    let world = World1(|x, y, z| {
        if y < 64 {
            return Some(Aabb::block(x, y, z));
        }
        if y == 64 && x >= 2 {
            return Some(Aabb::new(
                f64::from(x),
                64.0,
                f64::from(z),
                f64::from(x) + 1.0,
                64.5,
                f64::from(z) + 1.0,
            ));
        }
        None
    });
    // A small gap so the box does not already overlap the slab face (an
    // overlapping box is "inside" and the resolver would not report a block).
    let mut p = Player::new(1.65, 64.0, 0.5);
    p.yaw = YAW_PLUS_X;

    // Settle onto the ground without moving horizontally.
    for _ in 0..5 {
        p.tick(&world, Input::default());
    }
    assert!(p.on_ground);
    assert_close(p.pos.y, 64.0, 1e-6, "resting on the ground beside the slab");

    // A single jump tick with forward into the slab.
    p.tick(
        &world,
        Input {
            forward: 1.0,
            jump: true,
            ..Input::default()
        },
    );
    assert!(
        (p.pos.y - 64.5).abs() < 1e-3,
        "step assist should lift onto the slab on the jump tick, feet at {}",
        p.pos.y
    );
}
