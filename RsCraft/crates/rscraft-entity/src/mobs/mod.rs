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
    match mob.def.name {
        "Pig" | "Cow" | "Sheep" | "Chicken" | "MushroomCow" => animal(mob),
        "Zombie" | "ZombieVillager" => zombie(mob),
        "Skeleton" => skeleton(mob),
        "Spider" | "CaveSpider" => spider(mob),
        "Creeper" => creeper(mob),
        _ => animal(mob),
    }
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

fn zombie(mob: &mut Mob) {
    mob.tasks.add(0, FloatGoal);
    mob.tasks.add(2, MeleeGoal { speed: 1.0 });
    mob.tasks.add(7, WanderGoal::new(1.0));
    mob.tasks.add(8, LookAtPlayerGoal { range: 8.0 });
    mob.target_tasks.add(1, NearestPlayerTarget { range: 35.0 });
}

fn skeleton(mob: &mut Mob) {
    mob.tasks.add(0, FloatGoal);
    mob.tasks.add(2, RangedGoal { cooldown: 20 });
    mob.tasks.add(7, WanderGoal::new(1.0));
    mob.tasks.add(8, LookAtPlayerGoal { range: 8.0 });
    mob.target_tasks.add(1, NearestPlayerTarget { range: 16.0 });
}

fn spider(mob: &mut Mob) {
    mob.tasks.add(0, FloatGoal);
    mob.tasks.add(3, LeapGoal);
    mob.tasks.add(4, MeleeGoal { speed: 1.0 });
    mob.tasks.add(7, WanderGoal::new(1.0));
    mob.target_tasks.add(1, NearestPlayerTarget { range: 16.0 });
    // 1.8 spiders are neutral in daylight; the caller decides whether to target.
}

fn creeper(mob: &mut Mob) {
    mob.tasks.add(0, FloatGoal);
    mob.tasks.add(1, SwellGoal);
    mob.tasks.add(2, MeleeGoal { speed: 1.0 });
    mob.tasks.add(7, WanderGoal::new(1.0));
    mob.target_tasks.add(1, NearestPlayerTarget { range: 16.0 });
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

#[derive(Debug)]
struct NearestPlayerTarget {
    range: f32,
}
impl AiTask for NearestPlayerTarget {
    fn mutex_bits(&self) -> i32 {
        0
    }
    fn should_execute(&mut self, cx: &mut AiContext) -> bool {
        cx.mob.target.is_none_or(|t| {
            let dx = t.pos[0] - cx.mob.pos[0];
            let dz = t.pos[2] - cx.mob.pos[2];
            (dx * dx + dz * dz).sqrt() > f64::from(self.range) * 1.5
        })
    }
    fn update(&mut self, cx: &mut AiContext) {
        // `target` is filled by Mob::tick's caller through Mob::set_target.
        if let Some(t) = cx.mob.target
            && !t.is_player
        {
            cx.mob.target = None;
        }
    }
}

#[derive(Debug)]
struct MeleeGoal {
    speed: f32,
}
impl AiTask for MeleeGoal {
    fn mutex_bits(&self) -> i32 {
        MOVE
    }
    fn should_execute(&mut self, cx: &mut AiContext) -> bool {
        cx.mob.target.is_some()
    }
    fn update(&mut self, cx: &mut AiContext) {
        let Some(target) = cx.mob.target else { return };
        let dx = target.pos[0] - cx.mob.pos[0];
        let dy = target.pos[1] - cx.mob.pos[1];
        let dz = target.pos[2] - cx.mob.pos[2];
        let distance = (dx * dx + dy * dy + dz * dz).sqrt();
        if distance > 1.6 {
            cx.mob
                .move_toward([target.pos[0], cx.mob.pos[1], target.pos[2]]);
        } else if cx.mob.attack_cooldown <= 0 {
            cx.mob.attack_cooldown = 20;
            let damage = cx.mob.def.attack_damage * self.speed;
            cx.mob.events.push(MobEvent::Attack {
                target: target.pos,
                damage,
            });
        }
    }
}

#[derive(Debug)]
struct RangedGoal {
    cooldown: i32,
}
impl AiTask for RangedGoal {
    fn mutex_bits(&self) -> i32 {
        MOVE
    }
    fn should_execute(&mut self, cx: &mut AiContext) -> bool {
        cx.mob.target.is_some()
    }
    fn update(&mut self, cx: &mut AiContext) {
        let Some(target) = cx.mob.target else { return };
        let dx = target.pos[0] - cx.mob.pos[0];
        let dz = target.pos[2] - cx.mob.pos[2];
        if dx * dx + dz * dz > 25.0 {
            cx.mob
                .move_toward([target.pos[0], cx.mob.pos[1], target.pos[2]]);
        }
        if cx.mob.attack_cooldown <= 0 {
            cx.mob.attack_cooldown = self.cooldown;
            cx.mob.events.push(MobEvent::Shoot {
                from: [
                    cx.mob.pos[0],
                    cx.mob.pos[1] + cx.mob.eye_height(),
                    cx.mob.pos[2],
                ],
                at: target.pos,
            });
        }
    }
}

#[derive(Debug)]
struct LeapGoal;
impl AiTask for LeapGoal {
    fn mutex_bits(&self) -> i32 {
        MOVE | JUMP
    }
    fn should_execute(&mut self, cx: &mut AiContext) -> bool {
        cx.mob.on_ground
            && cx.mob.target.is_some_and(|t| {
                let dx = t.pos[0] - cx.mob.pos[0];
                let dz = t.pos[2] - cx.mob.pos[2];
                dx * dx + dz * dz < 16.0
            })
    }
    fn start(&mut self, cx: &mut AiContext) {
        if let Some(t) = cx.mob.target {
            cx.mob.motion[1] = 0.42;
            cx.mob.move_toward([t.pos[0], cx.mob.pos[1], t.pos[2]]);
        }
    }
}

#[derive(Debug)]
struct SwellGoal;
impl AiTask for SwellGoal {
    fn mutex_bits(&self) -> i32 {
        0
    }
    fn should_execute(&mut self, cx: &mut AiContext) -> bool {
        cx.mob.target.is_some_and(|t| {
            let dx = t.pos[0] - cx.mob.pos[0];
            let dz = t.pos[2] - cx.mob.pos[2];
            dx * dx + dz * dz < 9.0
        })
    }
    fn update(&mut self, cx: &mut AiContext) {
        cx.mob.fuse += 1;
        if cx.mob.fuse >= 30 {
            cx.mob.events.push(MobEvent::Explode {
                pos: cx.mob.pos,
                power: 3.0,
            });
            cx.mob.health = 0.0;
            cx.mob.death_time = 1;
            cx.mob.fuse = 0;
        }
    }
    fn reset(&mut self, cx: &mut AiContext) {
        cx.mob.fuse = -1;
    }
}

/// Sets the mob's current target; call before `Mob::tick` from the caller.
pub fn set_target(mob: &mut Mob, target: Option<Target>) {
    mob.target = target;
}

/// Convenience for tests and simple hosts: points a mob at a player position.
pub fn target_player(mob: &mut Mob, pos: [f64; 3]) {
    set_target(
        mob,
        Some(Target {
            pos,
            is_player: true,
        }),
    );
}

/// The mob's registry definition, for callers that only have a `Mob`.
pub fn definition(mob: &Mob) -> &'static MobDef {
    mob.def
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mob::tests::TestWorld;

    #[test]
    fn core_mobs_get_their_1_8_task_lists() {
        let zombie = Mob::new("Zombie", 0.5, 65.0, 0.5, 1).expect("zombie");
        assert!(!zombie.tasks.is_empty());
        assert!(!zombie.target_tasks.is_empty());
        let pig = Mob::new("Pig", 0.5, 65.0, 0.5, 1).expect("pig");
        assert!(!pig.tasks.is_empty());
        assert!(pig.target_tasks.is_empty());
    }

    #[test]
    fn a_creeper_explodes_after_thirty_fuse_ticks() {
        let world = TestWorld::flat(64);
        let mut creeper = Mob::new("Creeper", 0.5, 64.0, 0.5, 7).expect("creeper");
        target_player(&mut creeper, [0.5, 64.0, 2.5]);
        let mut exploded = false;
        for _ in 0..80 {
            for event in creeper.tick(&world) {
                if matches!(event, MobEvent::Explode { .. }) {
                    exploded = true;
                }
            }
        }
        assert!(exploded, "creeper never exploded");
    }

    #[test]
    fn a_skeleton_shoots_at_its_target() {
        let world = TestWorld::flat(64);
        let mut skeleton = Mob::new("Skeleton", 0.5, 64.0, 0.5, 3).expect("skeleton");
        target_player(&mut skeleton, [0.5, 64.0, 12.0]);
        let mut shots = 0;
        for _ in 0..60 {
            for event in skeleton.tick(&world) {
                if matches!(event, MobEvent::Shoot { .. }) {
                    shots += 1;
                }
            }
        }
        assert!(shots >= 1);
    }
}
