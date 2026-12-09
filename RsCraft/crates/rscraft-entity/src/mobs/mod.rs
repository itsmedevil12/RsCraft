//! The 1.8.9 goal lists for the core mobs.
//!
//! Each function mirrors the mob class constructor's `tasks.addTask(...)`
//! calls in priority order. Goals are deliberately small; the authority for the
//! numbers and the differences from Horizon are in `entity-diffs.md`.

use crate::ai::{AiContext, AiTask};
use crate::data::MobDef;
use crate::mob::{Mob, MobEvent, Target};

const MOVE: i32 = 1;
const LOOK: i32 = 2;
const JUMP: i32 = 4;

/// Adds the tasks for `mob`'s species.
pub fn install(mob: &mut Mob) {
    // The hostile mob task lists are added in the next commit; until then every
    // mob gets the animal set.
    animal(mob);
}

fn animal(mob: &mut Mob) {
    mob.tasks.add(0, FloatGoal);
    mob.tasks.add(1, PanicGoal { away: [0.0; 3] });
    mob.tasks.add(2, BreedGoal);
    mob.tasks.add(3, TemptGoal);
    mob.tasks.add(4, FollowParentGoal);
    mob.tasks.add(5, WanderGoal::new(1.0));
    mob.tasks.add(6, LookAtPlayerGoal { range: 6.0 });
    mob.tasks.add(7, RandomLookGoal);
}

// --- shared goals --------------------------------------------------------

#[derive(Debug)]
struct FloatGoal;
impl AiTask for FloatGoal {
    fn mutex_bits(&self) -> i32 {
        JUMP
    }
    fn should_execute(&mut self, cx: &mut AiContext) -> bool {
        cx.mob.pos[1] < 0.0
    }
    fn update(&mut self, cx: &mut AiContext) {
        cx.mob.motion[1] += 0.04;
    }
}

#[derive(Debug)]
struct PanicGoal {
    away: [f64; 3],
}
impl AiTask for PanicGoal {
    fn mutex_bits(&self) -> i32 {
        MOVE
    }
    fn should_execute(&mut self, cx: &mut AiContext) -> bool {
        cx.mob.hurt_time > 0
    }
    fn start(&mut self, cx: &mut AiContext) {
        let dx = cx.mob.pos[0] - cx.mob.prev_pos[0];
        let dz = cx.mob.pos[2] - cx.mob.prev_pos[2];
        let length = (dx * dx + dz * dz).sqrt().max(0.01);
        self.away = [
            cx.mob.pos[0] + dx / length * 8.0,
            cx.mob.pos[1],
            cx.mob.pos[2] + dz / length * 8.0,
        ];
    }
    fn update(&mut self, cx: &mut AiContext) {
        cx.mob.move_toward(self.away);
    }
}

#[derive(Debug)]
struct BreedGoal;
impl AiTask for BreedGoal {
    fn mutex_bits(&self) -> i32 {
        MOVE
    }
    fn should_execute(&mut self, _cx: &mut AiContext) -> bool {
        false // breeding needs two mobs; out of scope for one-entity ticks
    }
}

#[derive(Debug)]
struct TemptGoal;
impl AiTask for TemptGoal {
    fn mutex_bits(&self) -> i32 {
        MOVE
    }
    fn should_execute(&mut self, _cx: &mut AiContext) -> bool {
        false // needs the player's held item, which this crate does not model
    }
}

#[derive(Debug)]
struct FollowParentGoal;
impl AiTask for FollowParentGoal {
    fn mutex_bits(&self) -> i32 {
        MOVE
    }
    fn should_execute(&mut self, _cx: &mut AiContext) -> bool {
        false // babies are out of scope
    }
}

#[derive(Debug)]
struct WanderGoal {
    target: Option<[f64; 3]>,
    cooldown: i32,
    speed: f64,
}
impl WanderGoal {
    fn new(speed: f64) -> Self {
        Self {
            target: None,
            cooldown: 0,
            speed,
        }
    }
}
impl AiTask for WanderGoal {
    fn mutex_bits(&self) -> i32 {
        MOVE
    }
    fn should_execute(&mut self, cx: &mut AiContext) -> bool {
        if self.cooldown > 0 {
            self.cooldown -= 1;
            return false;
        }
        if self.target.is_none() && cx.rng.next_int_bound(120) == 0 {
            let x = cx.mob.pos[0] + f64::from(cx.rng.next_int_bound(17) - 8);
            let z = cx.mob.pos[2] + f64::from(cx.rng.next_int_bound(17) - 8);
            self.target = Some([x, cx.mob.pos[1], z]);
            true
        } else {
            false
        }
    }
    fn continue_executing(&mut self, cx: &mut AiContext) -> bool {
        self.target
            .is_some_and(|t| (t[0] - cx.mob.pos[0]).abs() + (t[2] - cx.mob.pos[2]).abs() > 1.0)
    }
    fn update(&mut self, cx: &mut AiContext) {
        if let Some(target) = self.target {
            cx.mob.move_toward(target);
        }
    }
    fn reset(&mut self, _cx: &mut AiContext) {
        self.target = None;
        self.cooldown = 40;
    }
}

#[derive(Debug)]
struct LookAtPlayerGoal {
    range: f32,
}
impl AiTask for LookAtPlayerGoal {
    fn mutex_bits(&self) -> i32 {
        LOOK
    }
    fn should_execute(&mut self, cx: &mut AiContext) -> bool {
        cx.mob.target.is_some_and(|t| {
            let dx = t.pos[0] - cx.mob.pos[0];
            let dz = t.pos[2] - cx.mob.pos[2];
            (dx * dx + dz * dz).sqrt() <= f64::from(self.range)
        })
    }
    fn update(&mut self, cx: &mut AiContext) {
        if let Some(t) = cx.mob.target {
            let dx = t.pos[0] - cx.mob.pos[0];
            let dz = t.pos[2] - cx.mob.pos[2];
            cx.mob.yaw = (-dx).atan2(dz) as f32;
        }
    }
}

#[derive(Debug)]
struct RandomLookGoal;
impl AiTask for RandomLookGoal {
    fn mutex_bits(&self) -> i32 {
        LOOK
    }
    fn should_execute(&mut self, cx: &mut AiContext) -> bool {
        cx.rng.next_int_bound(40) == 0
    }
    fn update(&mut self, cx: &mut AiContext) {
        cx.mob.yaw += (cx.rng.next_float() - 0.5) * 0.5;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mob::tests::TestWorld;

    #[test]
    fn core_mobs_get_their_1_8_task_lists() {
        let pig = Mob::new("Pig", 0.5, 65.0, 0.5, 1).expect("pig");
        assert!(!pig.tasks.is_empty());
        assert!(pig.target_tasks.is_empty());
    }
}
