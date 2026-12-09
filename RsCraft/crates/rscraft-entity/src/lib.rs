//! Minecraft 1.8.9 mobs.
//!
//! * [`data`] is the complete 1.8.9 living `EntityList` (id, name, class,
//!   hitbox, attributes, XP, drops, spawn egg), generated from a Java probe.
//! * [`ai`] is 1.8's `EntityAITasks`: priority order, mutex bits,
//!   `shouldExecute` / `continueExecuting`, and per-tick updates.
//! * [`mob`] is a living entity with 1.8 movement (axis-separated AABB
//!   collision, step-up, gravity) on top of [`rscraft_physics`].
//! * [`mobs`] gives each core mob its 1.8 goal list.
//! * [`path`] is a small A* over block positions for the ground navigator.
//! * [`spawn`] has the 1.8 spawn groups, biome lists and despawn rules.
//!
//! Nothing here owns a world: [`EntityWorld`] is the interface a caller
//! implements (and `rscraft_world::World` implements it for convenience).
#![forbid(unsafe_code)]

pub mod ai;
pub mod data;
mod generated;
pub mod mob;
pub mod mobs;
pub mod path;
pub mod spawn;

pub use ai::{AiContext, AiTask, AiTasks};
pub use data::{EggColours, MobDef, MobDrop, mob, mob_by_id, mobs};
pub use mob::{EntityWorld, Mob, MobEvent, Target};
pub use path::PathFinder;
pub use spawn::{SpawnRules, biome_allows, can_spawn, despawn_distance};

/// How much a value can be trusted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Certainty {
    Certain,
    Uncertain(&'static str),
}

impl Certainty {
    pub const fn is_uncertain(self) -> bool {
        matches!(self, Self::Uncertain(_))
    }
}
