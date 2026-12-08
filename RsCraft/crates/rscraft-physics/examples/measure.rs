//! Prints the steady-state walk/sprint/sneak speeds and the jump apex a single
//! 1.8.9 player produces, so the numbers behind the tests can be eyed directly.
//!
//! Run with: `cargo run --example measure`

use rscraft_physics::aabb::Aabb;
use rscraft_physics::{Input, Player, TICKS_PER_SECOND, World};

struct Flat {
    top: i32,
}

impl World for Flat {
    fn collision_box(&self, x: i32, y: i32, z: i32) -> Option<Aabb> {
        (y < self.top).then(|| Aabb::block(x, y, z))
    }
}

const YAW_PLUS_X: f32 = -90.0;

fn steady_speed(input: Input) -> f64 {
    let world = Flat { top: 64 };
    let mut p = Player::new(0.5, 64.0, 0.5);
    p.yaw = YAW_PLUS_X;
    for _ in 0..120 {
        p.tick(&world, input);
    }
    let start = p.pos.x;
    let ticks = 40;
    for _ in 0..ticks {
        p.tick(&world, input);
    }
    (p.pos.x - start) / f64::from(ticks) * TICKS_PER_SECOND
}

fn jump_apex() -> f64 {
    let world = Flat { top: 64 };
    let mut p = Player::new(0.5, 64.0, 0.5);
    for _ in 0..5 {
        p.tick(&world, Input::default());
    }
    let ground = p.pos.y;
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
    apex - ground
}

fn main() {
    println!(
        "walk   {:.3} blocks/s (vanilla ~4.317)",
        steady_speed(Input {
            forward: 1.0,
            ..Input::default()
        })
    );
    println!(
        "sprint {:.3} blocks/s (vanilla ~5.612)",
        steady_speed(Input {
            forward: 1.0,
            sprint: true,
            ..Input::default()
        })
    );
    println!(
        "sneak  {:.3} blocks/s (vanilla ~1.295)",
        steady_speed(Input {
            forward: 1.0,
            sneak: true,
            ..Input::default()
        })
    );
    println!("jump   {:.4} blocks   (vanilla ~1.249)", jump_apex());
}
