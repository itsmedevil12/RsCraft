//! The 1.8.9 mob registry.
//!
//! Ids, names, classes, hitboxes, health and attributes come from
//! `tools/probe/MobProbe.java`, which instantiates every living `EntityList`
//! entry against a null world and reads its attribute map. XP and drops are
//! transcribed from the mob classes and flagged [`Certainty::Uncertain`] where
//! they depend on randomness or conditions.

use crate::Certainty;
use rscraft_items::ItemId;

/// One mob.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MobDef {
    /// 1.8.9 `EntityList` id.
    pub id: u8,
    /// Registry name (`Pig`, `PigZombie`, ...).
    pub name: &'static str,
    pub class: &'static str,
    pub width: f32,
    pub height: f32,
    pub health: f32,
    /// `movementSpeed` base value.
    pub speed: f32,
    pub follow_range: f32,
    /// `attackDamage` base value, 0 when the mob has none.
    pub attack_damage: f32,
    pub knockback_resistance: f32,
    pub xp: u16,
    pub drops: &'static [MobDrop],
    pub egg: Option<EggColours>,
    pub certainty: Certainty,
}

/// One drop roll.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MobDrop {
    pub item: ItemId,
    pub min: u8,
    pub max: u8,
    /// 1.0 for the base drop; lower for the rare extras that are transcribed as
    /// separate entries.
    pub chance: f32,
}

/// Spawn-egg colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EggColours {
    pub base: u32,
    pub spots: u32,
}

pub use crate::generated::{MOB_TABLE, SPAWN_GROUPS};

/// Every living mob.
pub fn mobs() -> &'static [MobDef] {
    MOB_TABLE
}

/// Look up by registry name.
pub fn mob(name: &str) -> Option<&'static MobDef> {
    MOB_TABLE.iter().find(|mob| mob.name == name)
}

/// Look up by network/EntityList id.
pub fn mob_by_id(id: u8) -> Option<&'static MobDef> {
    MOB_TABLE.iter().find(|mob| mob.id == id)
}

/// The spawn group for a mob, if it has one in 1.8.9.
pub fn spawn_group(name: &str) -> Option<(u8, u8, u16, &'static str)> {
    SPAWN_GROUPS
        .iter()
        .find(|(n, ..)| *n == name)
        .map(|&(_, lo, hi, weight, habitat)| (lo, hi, weight, habitat))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probe() -> &'static str {
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tools/data/mobs.tsv"
        ))
    }

    #[test]
    fn the_table_matches_the_probe_row_for_row() {
        let mut rows = 0;
        for line in probe().lines() {
            if !line.starts_with("#mobs\t") {
                continue;
            }
            let f: Vec<&str> = line.split('\t').collect();
            if f[1] == "id" {
                continue;
            }
            let def = mob_by_id(f[1].parse().expect("id")).expect("probe id in table");
            assert_eq!(def.name, f[2]);
            assert_eq!(def.class, f[3]);
            assert!((def.width - f[4].parse::<f32>().unwrap()).abs() < 1e-4);
            assert!((def.height - f[5].parse::<f32>().unwrap()).abs() < 1e-4);
            assert_eq!(def.health, f[6].parse::<f32>().unwrap(), "{}", def.name);
            if f[7] != "-" {
                assert!(
                    (def.speed - f[7].parse::<f32>().unwrap()).abs() < 1e-5,
                    "{}",
                    def.name
                );
            }
            if f[8] != "-" {
                assert!(
                    (def.follow_range - f[8].parse::<f32>().unwrap()).abs() < 1e-5,
                    "{}",
                    def.name
                );
            }
            if f[9] != "-" {
                assert!(
                    (def.attack_damage - f[9].parse::<f32>().unwrap()).abs() < 1e-5,
                    "{}",
                    def.name
                );
            }
            if f[10] != "-" {
                assert!(
                    (def.knockback_resistance - f[10].parse::<f32>().unwrap()).abs() < 1e-5,
                    "{}",
                    def.name
                );
            }
            let base: i64 = f[11].parse().unwrap();
            let spots: i64 = f[12].parse().unwrap();
            match def.egg {
                Some(egg) => {
                    assert_eq!(egg.base, base as u32);
                    assert_eq!(egg.spots, spots as u32);
                }
                None => assert!(base < 0 && spots < 0),
            }
            rows += 1;
        }
        assert_eq!(rows, MOB_TABLE.len());
        assert_eq!(rows, 32);
    }

    #[test]
    fn core_mobs_have_1_8_9_values() {
        let pig = mob("Pig").expect("pig");
        assert_eq!(pig.health, 10.0);
        assert_eq!((pig.width, pig.height), (0.9, 0.9));
        assert_eq!(pig.drops[0].item, ItemId::new(319));
        let zombie = mob("Zombie").expect("zombie");
        assert_eq!(zombie.health, 20.0);
        assert_eq!((zombie.width, zombie.height), (0.6, 1.95));
        assert_eq!(zombie.attack_damage, 3.0);
        assert_eq!(zombie.xp, 5);
    }

    #[test]
    fn every_mob_has_a_known_drop_or_is_flagged() {
        for def in MOB_TABLE {
            if def.drops.is_empty() {
                assert!(
                    def.certainty.is_uncertain() || matches!(def.name, "EnderDragon" | "Villager"),
                    "{} has no drops and is marked certain",
                    def.name
                );
            }
        }
    }
}
