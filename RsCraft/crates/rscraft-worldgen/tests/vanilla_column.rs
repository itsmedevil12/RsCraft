//! Pins one column of real server terrain, so the density pass cannot drift.
//!
//! The column below was read out of a vanilla 1.8.9 Anvil world with seed 12345, at
//! chunk (-28, -4), local x 0, z 0, and pasted here so the test does not need the
//! world dump (which is local-only). Ids are the raw block ids: 1 stone, 2 grass,
//! 3 dirt, 7 bedrock, 0 air.
//!
//! Two things are asserted. The surface, which is what the density field decides:
//! this crate writes stone up to y = 68 and the server has stone to 68 with dirt and
//! grass on top at 69..71. And the cave at y = 22..24, which the server carved and
//! this crate does not yet: pinning it here is deliberate, so that adding caves has
//! to come with an update to this test rather than silently changing the terrain.

use rscraft_worldgen::density::DensityField;
use rscraft_worldgen::layer::overworld_biome_map;

/// `y = 0..=80` from the real world, chunk (-28, -4), column (0, 0).
const VANILLA_COLUMN: [u16; 81] = [
    7, 1, 1, 7, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 3, 3, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];

fn column() -> Vec<u16> {
    let mut biomes = overworld_biome_map(12345);
    let mut field = DensityField::new(12345);
    let grid = biomes.get_ints(-28 * 4 - 2, -4 * 4 - 2, 10, 10);
    let mut biome_grid = [0i32; 100];
    biome_grid.copy_from_slice(&grid[..100]);
    field.initialize(-28, -4, &biome_grid);

    let mut blocks = vec![rscraft_worldgen::blocks::AIR; 65536];
    field.fill_terrain(&mut blocks);
    (0..=80).map(|y| blocks[(y << 8)].id()).collect()
}

#[test]
fn the_density_pass_reproduces_a_real_vanilla_column() {
    let mine = column();

    // The server's surface is stone to 68, then dirt and grass to 71. Dirt and grass
    // come from the surface-layer stage, which this crate does not model, so its stone
    // runs all the way to the height the server puts grass at. Both sides must agree
    // on that height, which is the number the density field actually decides.
    let ref_top = VANILLA_COLUMN
        .iter()
        .rposition(|&id| id != 0)
        .expect("the reference column is not empty");
    let my_top_stone = mine.iter().rposition(|&id| id == 1).expect("stone");
    assert_eq!(my_top_stone, ref_top, "surface height");
    assert_eq!(ref_top, 71);
    assert_eq!(
        (VANILLA_COLUMN[69], VANILLA_COLUMN[70], VANILLA_COLUMN[71]),
        (3, 3, 2),
        "dirt, dirt, grass"
    );
    assert!(VANILLA_COLUMN[72..].iter().all(|&id| id == 0));
    assert!(mine[72..].iter().all(|&id| id == 0));

    // Below the surface the two agree except inside the cave the server carved.
    let cave: Vec<usize> = (1..=68).filter(|&y| VANILLA_COLUMN[y] == 0).collect();
    assert_eq!(cave, vec![22, 23, 24], "the carved cave in this column");
    // Bedrock (id 7) is also a later stage, so where the server has it this crate has
    // plain stone; everywhere else inside the terrain the two must agree exactly.
    for y in 1..=68 {
        if VANILLA_COLUMN[y] == 0 || VANILLA_COLUMN[y] == 7 {
            assert_eq!(mine[y], 1, "y {y}: filler where the server has cave or bedrock");
        } else {
            assert_eq!(mine[y], VANILLA_COLUMN[y], "y {y}");
        }
    }
}

#[test]
fn the_column_is_not_all_stone_or_all_air() {
    let mine = column();
    let stone = mine.iter().filter(|&&id| id == 1).count();
    assert!(stone > 50, "the column should be mostly stone, saw {stone}");
    assert!(mine.iter().any(|&id| id == 0), "and it should end in air");
}
