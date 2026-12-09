//! A living 1.8.9 mob: movement, health and its task lists.

use crate::ai::{AiContext, AiTasks};
use crate::data::{MobDef, mob};
use rscraft_physics::aabb::Aabb;
use rscraft_worldgen::random::JavaRandom;

/// A block query interface. The entity crate never owns a world.
pub trait EntityWorld {
    /// Collision box of a block, if it has one.
    fn collision_box(&self, x: i32, y: i32, z: i32) -> Option<Aabb>;
    /// Whether a block is air (pathfinder).
    fn is_air(&self, x: i32, y: i32, z: i32) -> bool;
    /// Combined light level 0..=15 (spawning and daylight burning).
    fn light(&self, x: i32, y: i32, z: i32) -> u8;
    /// 1.8 biome id at a column (spawning).
    fn biome(&self, x: i32, z: i32) -> u8;
}

/// A point another entity occupies, for targeting.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub pos: [f64; 3],
    pub is_player: bool,
}

/// Something a mob did this tick, for the caller (sounds, arrows, explosions).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MobEvent {
    Hurt {
        damage: f32,
    },
    Died {
        xp: u16,
        drops: &'static [crate::data::MobDrop],
    },
    Attack {
        target: [f64; 3],
        damage: f32,
    },
    Shoot {
        from: [f64; 3],
        at: [f64; 3],
    },
    Explode {
        pos: [f64; 3],
        power: f32,
    },
    Sound(&'static str),
}

/// One living entity.
pub struct Mob {
    pub def: &'static MobDef,
    pub pos: [f64; 3],
    pub prev_pos: [f64; 3],
    pub motion: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    pub health: f32,
    pub hurt_time: i32,
    pub death_time: i32,
    pub age: i32,
    pub fire_ticks: i32,
    /// 1.8 `tasks` and `targetTasks`.
    pub tasks: AiTasks,
    pub target_tasks: AiTasks,
    pub target: Option<Target>,
    /// Ground path waypoints, world coordinates.
    pub path: Vec<[f64; 3]>,
    pub attack_cooldown: i32,
    pub fuse: i32,
    pub rng: JavaRandom,
    pub rng_seed: i64,
    pub no_ai: bool,
    /// Events produced by goals during this tick.
    pub events: Vec<MobEvent>,
}

impl Mob {
    /// Creates a mob by registry name. `seed` seeds its 1.8 `Random`.
    pub fn new(name: &str, x: f64, y: f64, z: f64, seed: i64) -> Option<Self> {
        let def = mob(name)?;
        let mut mob = Self {
            def,
            pos: [x, y, z],
            prev_pos: [x, y, z],
            motion: [0.0; 3],
            yaw: 0.0,
            pitch: 0.0,
            on_ground: false,
            health: def.health,
            hurt_time: 0,
            death_time: 0,
            age: 0,
            fire_ticks: 0,
            tasks: AiTasks::new(),
            target_tasks: AiTasks::new(),
            target: None,
            path: Vec::new(),
            attack_cooldown: 0,
            fuse: -1,
            rng: JavaRandom::new(seed),
            rng_seed: seed,
            no_ai: false,
            events: Vec::new(),
        };
        crate::mobs::install(&mut mob);
        Some(mob)
    }

    pub fn width(&self) -> f32 {
        self.def.width
    }

    pub fn height(&self) -> f32 {
        self.def.height
    }

    pub fn is_alive(&self) -> bool {
        self.health > 0.0
    }

    pub fn eye_height(&self) -> f64 {
        f64::from(self.def.height) * 0.85
    }

    pub fn bounding_box(&self) -> Aabb {
        let half = f64::from(self.def.width) * 0.5;
        Aabb::new(
            self.pos[0] - half,
            self.pos[1],
            self.pos[2] - half,
            self.pos[0] + half,
            self.pos[1] + f64::from(self.def.height),
            self.pos[2] + half,
        )
    }

    /// Applies damage, with 1.8's hurt cooldown of 10 ticks.
    pub fn damage(&mut self, amount: f32) -> bool {
        if !self.is_alive() || self.hurt_time > 10 || amount <= 0.0 {
            return false;
        }
        self.health -= amount;
        self.hurt_time = 10;
        if self.health <= 0.0 {
            self.health = 0.0;
            self.death_time = 1;
        }
        true
    }

    /// Runs one 20 TPS tick. AI uses `tasks`; `target_tasks` may set `target`.
    pub fn tick(&mut self, world: &dyn EntityWorld) -> Vec<MobEvent> {
        let mut events = std::mem::take(&mut self.events);
        self.prev_pos = self.pos;
        self.age = self.age.wrapping_add(1);
        if self.hurt_time > 0 {
            self.hurt_time -= 1;
        }
        if self.death_time > 0 {
            self.death_time += 1;
            if self.death_time > 20 {
                events.push(MobEvent::Died {
                    xp: self.def.xp,
                    drops: self.def.drops,
                });
            }
            return events;
        }
        if !self.is_alive() {
            return events;
        }
        if !self.no_ai {
            // Take the task lists out so the context can hold `&mut self`.
            let mut tasks = std::mem::take(&mut self.tasks);
            let mut target_tasks = std::mem::take(&mut self.target_tasks);
            let mut rng = JavaRandom::new(self.rng_seed ^ i64::from(self.age));
            let mut cx = AiContext {
                mob: self,
                world,
                rng: &mut rng,
            };
            target_tasks.tick(&mut cx);
            tasks.tick(&mut cx);
            self.tasks = tasks;
            self.target_tasks = target_tasks;
        }
        self.travel(world);
        if self.pos[1] < -20.0 {
            self.health = 0.0;
            self.death_time = 1;
        }
        events
    }

    /// 1.8 EntityLiving travel, simplified to the terms mobs use.
    fn travel(&mut self, world: &dyn EntityWorld) {
        if self.on_ground {
            let slipperiness = 0.6f32; // default block
            let friction = slipperiness * 0.91;
            self.motion[0] *= f64::from(friction);
            self.motion[2] *= f64::from(friction);
            self.motion[1] *= 0.98;
        } else {
            self.motion[0] *= 0.91;
            self.motion[2] *= 0.91;
            self.motion[1] -= 0.08;
            self.motion[1] *= 0.98;
        }
        self.move_by(world, self.motion[0], self.motion[1], self.motion[2]);
    }

    /// Moves with axis-separated collision, matching 1.8 `Entity.moveEntity`.
    pub fn move_by(&mut self, world: &dyn EntityWorld, dx: f64, dy: f64, dz: f64) {
        let box_in = self.bounding_box();
        let (mx, my, mz) = world_offsets(world, box_in, dx, dy, dz);
        self.pos[0] += mx;
        self.pos[1] += my;
        self.pos[2] += mz;
        if (mx - dx).abs() > 1e-9 {
            self.motion[0] = 0.0;
        }
        if (my - dy).abs() > 1e-9 {
            self.motion[1] = 0.0;
            self.on_ground = my < 0.0;
        }
        if (mz - dz).abs() > 1e-9 {
            self.motion[2] = 0.0;
        }
        self.on_ground = self.grounded(world);
    }

    fn try_step(&mut self, _world: &dyn EntityWorld, _dx: f64, _dz: f64) -> bool {
        false
    }

    fn grounded(&self, world: &dyn EntityWorld) -> bool {
        self.bounding_box()
            .offset(0.0, -0.02, 0.0)
            .intersects_blocks(world)
    }

    /// Moves toward `target` at the mob's movement speed for one tick.
    pub fn move_toward(&mut self, target: [f64; 3]) {
        let dx = target[0] - self.pos[0];
        let dz = target[2] - self.pos[2];
        let length = (dx * dx + dz * dz).sqrt();
        if length > 0.001 {
            let speed = f64::from(self.def.speed);
            self.motion[0] += dx / length * 0.1 * speed;
            self.motion[2] += dz / length * 0.1 * speed;
            self.yaw = (-dx).atan2(dz) as f32;
        }
    }
}

fn world_offsets(
    world: &dyn EntityWorld,
    box_in: Aabb,
    dx: f64,
    dy: f64,
    dz: f64,
) -> (f64, f64, f64) {
    // 1.8 resolves against each block box, with the block as `self` and the
    // entity as `other`, exactly like rscraft-physics's player.
    let x0 = (box_in.min_x + dx.min(0.0)).floor() as i32 - 1;
    let x1 = (box_in.max_x + dx.max(0.0)).floor() as i32 + 1;
    let y0 = (box_in.min_y + dy.min(0.0)).floor() as i32 - 1;
    let y1 = (box_in.max_y + dy.max(0.0)).floor() as i32 + 1;
    let z0 = (box_in.min_z + dz.min(0.0)).floor() as i32 - 1;
    let z1 = (box_in.max_z + dz.max(0.0)).floor() as i32 + 1;
    let mut box_now = box_in;
    let mut dy = dy;
    for x in x0..=x1 {
        for y in y0..=y1 {
            for z in z0..=z1 {
                if let Some(block) = world.collision_box(x, y, z) {
                    dy = block.calculate_y_offset(&box_now, dy);
                }
            }
        }
    }
    box_now = box_now.offset(0.0, dy, 0.0);
    let mut dx = dx;
    for x in x0..=x1 {
        for y in y0..=y1 {
            for z in z0..=z1 {
                if let Some(block) = world.collision_box(x, y, z) {
                    dx = block.calculate_x_offset(&box_now, dx);
                }
            }
        }
    }
    box_now = box_now.offset(dx, 0.0, 0.0);
    let mut dz = dz;
    for x in x0..=x1 {
        for y in y0..=y1 {
            for z in z0..=z1 {
                if let Some(block) = world.collision_box(x, y, z) {
                    dz = block.calculate_z_offset(&box_now, dz);
                }
            }
        }
    }
    (dx, dy, dz)
}

trait IntersectsBlocks {
    fn intersects_blocks(&self, world: &dyn EntityWorld) -> bool;
}

impl IntersectsBlocks for Aabb {
    fn intersects_blocks(&self, world: &dyn EntityWorld) -> bool {
        for x in self.min_x.floor() as i32..=self.max_x.floor() as i32 {
            for y in self.min_y.floor() as i32..=self.max_y.floor() as i32 {
                for z in self.min_z.floor() as i32..=self.max_z.floor() as i32 {
                    if let Some(block) = world.collision_box(x, y, z)
                        && self.intersects(&block)
                    {
                        return true;
                    }
                }
            }
        }
        false
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub struct TestWorld {
        pub top: i32,
    }

    impl TestWorld {
        pub fn flat(top: i32) -> Self {
            Self { top }
        }
    }

    impl EntityWorld for TestWorld {
        fn collision_box(&self, x: i32, y: i32, z: i32) -> Option<Aabb> {
            (y < self.top).then(|| Aabb::block(x, y, z))
        }
        fn is_air(&self, _x: i32, y: i32, _z: i32) -> bool {
            y >= self.top
        }
        fn light(&self, _x: i32, _y: i32, _z: i32) -> u8 {
            15
        }
        fn biome(&self, _x: i32, _z: i32) -> u8 {
            1
        }
    }

    impl rscraft_physics::World for TestWorld {
        fn collision_box(&self, x: i32, y: i32, z: i32) -> Option<Aabb> {
            EntityWorld::collision_box(self, x, y, z)
        }
    }

    pub fn test_mob() -> Mob {
        Mob::new("Pig", 0.5, 65.0, 0.5, 1).expect("pig")
    }

    #[test]
    fn a_mob_falls_onto_the_ground_and_stops() {
        let world = TestWorld::flat(64);
        let mut mob = test_mob();
        for _ in 0..80 {
            mob.tick(&world);
        }
        assert!((mob.pos[1] - 64.0).abs() < 1e-6, "y = {}", mob.pos[1]);
        assert!(mob.on_ground);
        assert!(mob.motion[1].abs() < 1e-6);
    }

    #[test]
    fn a_mob_cannot_walk_through_a_wall() {
        struct Wall;
        impl EntityWorld for Wall {
            fn collision_box(&self, x: i32, y: i32, z: i32) -> Option<Aabb> {
                (y < 64 || (x == 2 && y < 66)).then(|| Aabb::block(x, y, z))
            }
            fn is_air(&self, _x: i32, y: i32, _z: i32) -> bool {
                y >= 64
            }
            fn light(&self, _x: i32, _y: i32, _z: i32) -> u8 {
                15
            }
            fn biome(&self, _x: i32, _z: i32) -> u8 {
                1
            }
        }
        let world = Wall;
        let mut mob = test_mob();
        for _ in 0..100 {
            mob.motion[0] = 0.3;
            mob.tick(&world);
        }
        assert!(
            mob.pos[0] < 2.0,
            "walked through the wall at {}",
            mob.pos[0]
        );
    }
}
