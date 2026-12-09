//! 1.8.9 spawn groups, biome lists and despawn distance.
//!
//! The biome ids and names are `rscraft-worldgen::biome::BIOMES`; nothing here
//! invents a second biome list. Habitat classes are the coarse 1.8 groups:
//! animals on grass biomes, monsters in the dark of any overworld biome, slimes
//! in swamps, bats underground, ocelots in jungles.

use crate::data::spawn_group;
use crate::mob::EntityWorld;
use rscraft_worldgen::biome::{BIOMES, Biome};

/// A spawn entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpawnRules {
    pub name: &'static str,
    pub min: u8,
    pub max: u8,
    pub weight: u16,
}

impl SpawnRules {
    pub fn of(name: &'static str) -> Option<Self> {
        spawn_group(name).map(|(min, max, weight, _)| Self {
            name,
            min,
            max,
            weight,
        })
    }
}

fn biome_by_id(id: u8) -> Option<&'static Biome> {
    BIOMES.iter().find(|biome| biome.id == id)
}

/// Whether a habitat allows a biome.
pub fn biome_allows(habitat: &str, biome: &Biome) -> bool {
    let name = biome.name;
    match habitat {
        "grass" => matches!(
            name,
            "plains"
                | "forest"
                | "birch_forest"
                | "taiga"
                | "swampland"
                | "jungle"
                | "jungle_hills"
                | "jungle_edge"
                | "savanna"
                | "savanna_plateau"
                | "roofed_forest"
                | "extreme_hills"
                | "extreme_hills_with_trees"
                | "mega_taiga"
        ),
        "jungle" => name.starts_with("jungle"),
        "slime" => name == "swampland",
        "monster" => name != "mushroom_island" && name != "mushroom_island_shore",
        "cave" => true,
        _ => false,
    }
}

/// 1.8 `EntityLiving.getCanSpawnHere` plus `WorldEntitySpawner`'s checks.
pub fn can_spawn(name: &str, world: &dyn EntityWorld, x: i32, y: i32, z: i32) -> bool {
    let Some(group) = spawn_group(name) else {
        return false;
    };
    let Some(biome) = biome_by_id(world.biome(x, z)) else {
        return false;
    };
    let habitat = group.3;
    if habitat != "cave" && !biome_allows(habitat, biome) {
        return false;
    }
    if !world.is_air(x, y, z) || !world.is_air(x, y + 1, z) {
        return false;
    }
    if world.collision_box(x, y - 1, z).is_none() {
        return false;
    }
    let light = world.light(x, y, z);
    match habitat {
        "monster" => light <= 7,
        "slime" => y <= 40 || (light <= 7 && biome.name == "swampland"),
        _ => light >= 9,
    }
}

/// 1.8's mob despawn distance in blocks (`EntityLiving.despawnEntity`).
pub const fn despawn_distance() -> f64 {
    128.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mob::tests::TestWorld;

    struct SpawnWorld {
        top: i32,
        ground: i32,
        light: u8,
        biome: u8,
    }
    impl EntityWorld for SpawnWorld {
        fn collision_box(&self, x: i32, y: i32, z: i32) -> Option<rscraft_physics::aabb::Aabb> {
            (y < self.top).then(|| rscraft_physics::aabb::Aabb::block(x, y, z))
        }
        fn is_air(&self, _x: i32, y: i32, _z: i32) -> bool {
            y >= self.top
        }
        fn light(&self, _x: i32, _y: i32, _z: i32) -> u8 {
            self.light
        }
        fn biome(&self, _x: i32, _z: i32) -> u8 {
            self.biome
        }
    }

    #[test]
    fn animals_need_a_grassy_biome_and_light() {
        let plains = SpawnWorld {
            top: 64,
            ground: 64,
            light: 15,
            biome: 1,
        };
        assert!(can_spawn("Pig", &plains, 0, 64, 0));
        assert!(!can_spawn("Zombie", &plains, 0, 64, 0));
    }

    #[test]
    fn monsters_need_darkness() {
        let dark = SpawnWorld {
            top: 64,
            ground: 64,
            light: 3,
            biome: 1,
        };
        assert!(can_spawn("Zombie", &dark, 0, 64, 0));
        let lit = SpawnWorld {
            top: 64,
            ground: 64,
            light: 15,
            biome: 1,
        };
        assert!(!can_spawn("Zombie", &lit, 0, 64, 0));
    }

    #[test]
    fn a_desert_is_not_grass_and_a_swamp_is_slime() {
        let desert = SpawnWorld {
            top: 64,
            ground: 64,
            light: 15,
            biome: 2,
        };
        assert!(!can_spawn("Cow", &desert, 0, 64, 0));
        let swamp = SpawnWorld {
            top: 64,
            ground: 64,
            light: 3,
            biome: 6,
        };
        assert!(can_spawn("Slime", &swamp, 0, 64, 0));
        let _ = TestWorld::flat(64);
    }
}
